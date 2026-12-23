# Installed skill inspection implementation plan

Expected implementation size: 1900–2200 changed lines (L).
Fixed design denominator: 1000, live #1444/source assessment in frozen WORK:SCOPE.
File map: the measured implementation and required companions contain2010 changed
lines:773 product/Cargo,1131 tests/CI and106 documentation/schema. Platform readers,
actual-content comparison, explicit error/no-write coverage, native Windows proof
and direct consumer companions account for the corrected range. Design artifacts
are excluded. The fixed denominator and4000-line Forge checkpoint are unchanged.

Branch: feat/installed-skills-inspection-1444. BASE_BRANCH: main.
Pinned base: 271ee69f9e30582d68e813f434e3151801b516ae.
Authority: https://github.com/randomparity/bzr/issues/1444#issuecomment-8007720690.
Root approval: “Approve read-only installed skill inspection and schema 4.0.12”.
Required companion approval: “Include the existing inventory integration assertion”.
Use the associated installed-skills-inspection specification and ADR0254.
No exclusions or deferrals beyond the frozen charter. No new dependency/toolchain.

Execute directly in the assigned external worktree, never the primary checkout.
Each shell uses umask077 and the supplied task GH_HOST/GH_REPO/TMPDIR/PATH.
No nested review/VM operation without root grant. Retain #1447 priority and integrate
its coordinated result before final review. Guardrails: focused make test-one;
make check-commit; make lint; make skills-test; mandatory pre-push make test;
full make functional-test-all on root-coordinated private images.
Check host/target preflight and baseline results in private progress before build.
Preserve the full reviewed plan in a commit and private archive; remove this new
transient plan after Forge and before first branch review, without dangling links.
Use conventional scoped product commits, hook checks, and no skipped/red gates.

## Task 1: held-handle readers

Creates src/skills/reader.rs, reader_unix.rs, reader_windows.rs, reader_tests.rs.
Modifies src/skills/mod.rs and Cargo.toml only for the three approved feature names.
Covers C4 and read-error part of C5; readers have no installer or output knowledge.

Interfaces: Reader::open(&Path)->io::Result<Reader> traverses absolute roots;
child(&OsStr)->io::Result<Reader> opens one component; metadata()->io::Result<Metadata>;
names()->io::Result<Vec<OsString>> enumerates held directories;
read_limited(u64)->io::Result<Vec<u8>> reads a held regular file;
is_missing(&io::Error)->bool identifies tagged actual missing child lookups;
is_unsafe(&io::Error)->bool distinguishes unsafe nodes from genuine I/O failures.
Inventory owns status/error presentation; only Reader uses platform syscalls.
Existing rustix1.1.6 and windows-sys0.61.2 signatures were checked against registry
source; Context7 quota was unavailable. No version pins change.

Verification:
- Mode: focused-test. reader_reads_bounded_payload_from_physical_root and
  reader_errors_preserve_missing_paths in reader_tests.rs; absent reader support
  fails before implementation; focused green: make test-one T=skills::reader.
- Mode: focused-test. reader_rejects_links_and_replacement (Unix),
  reader_windows_rejects_reparse_and_replacement and
  reader_windows_held_root_ignores_in_place_reparse (Windows) exercise synthetic
  held-directory identity, component/leaf link rejection and enumeration.
  Expected red if opens/enumeration become path based; same focused command.
- Mode: focused-test. reader_propagates_os_read_error opens a fixture file with
  write-only access, passes its valid File into Reader::checked, and asserts the
  actual OS read failure survives read_limited. Expected red if errors are swallowed;
  same focused command. Test fixtures clean themselves through tempfile.
- Mode: focused-test. reader_windows_rejects_malformed_directory_records exercises
  the platform record parser with invalid lengths/offsets; expected red if bounds
  checks disappear; Windows CI runs the native reader module with presence checks.

Write the named tests before reader implementation. Fixture tests use canonical
physical tempfile roots so macOS /var aliases do not change the contract. Reuse
synthetic junction/DeviceIoControl fixture mechanics from the relevant previous
source via git show, without changing the original branch/worktree. No threads.
Mutation-check bounded reads, link rejection and actual read error propagation after
focused green, restore exact production bytes, then rerun focused checks.

Add `mod reader;` to skills/mod.rs. Enable Wdk_Foundation, Wdk_Storage_FileSystem,
and Win32_System_IO in the existing windows-sys feature array. Complete reader code:

### src/skills/reader.rs

```rust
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
```

### src/skills/reader_unix.rs

```rust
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
```

### src/skills/reader_windows.rs

```rust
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
```

Reader tests implement the cases above using only synthetic tempfile contents.
For the OS-read case, the complete extra test is:

```rust
#[test]
fn reader_propagates_os_read_error() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("write-only");
    fs::write(&path, b"payload").unwrap();
    let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
    let reader = Reader::checked(file).unwrap();
    let error = reader.read_limited(8).unwrap_err();
    assert!(!super::is_unsafe(&error));
    assert_ne!(error.kind(), std::io::ErrorKind::NotFound);
}
```

Tasks1–3 are focused iterations of one coupled production commit. Write their tests
first and observe expected red; implement the reader, collector, CLI call chain and
closed schema together before the first warning-free Clippy/full gate. No dead-code
suppression or intermediate shape mismatch is allowed. Focused reader checks run
within that assembled unit; Windows execution waits for native CI, never a Unix claim.

## Task 2: inventory inspection and shared installer policy

Modifies src/skills/{inventory,installer,inventory_tests}.rs and
src/output/resources/{skills,skills_tests}.rs. Covers C2–C5.

Interfaces: existing inventory()->Result<Vec<SkillRecord>> stays embedded-only;
inventory_for(AgentTarget,&InstallScope,Option<&Path>)->Result<Vec<SkillRecord>>
adds scoped observations. SkillRecord gains Vec<InstallationRecord> installations.
InstallationRecord has String layout/path and InstallationStatus status. The four
lowercase statuses derive Serialize, Copy, Eq. Installer's SENTINEL,
SENTINEL_MAX_BYTES, ResolvedDestination fields, selected_root, destinations_for and
parse_sentinel become pub(crate); their bodies and install callers do not change.

Verification:
- Mode: focused-test. installed_inventory_* in inventory_tests.rs covers matching
  managed bytes despite older provenance, changed/extra/missing/nested bytes,
  target file/absent target/invalid sentinel, all layouts and foreign continuation.
  Expected red with unconditional Installed or version-only comparison;
  focused green: make test-one T=installed_inventory.
- Mode: focused-test. installed_inventory_foreign_precedes_drift_and_errors_surface
  creates an alphabetically earlier differing file plus later linked/unreadable
  entry; expected red if comparison returns on the first drift. Same command.
- Mode: focused-test. installed_inventory_os_read_error_has_path_context invokes
  compare_file with a valid write-only fixture handle and expects BzrError::Io,
  operation/path/remedy. Expected red if genuine reads become status results.
- Mode: focused-test. installed_inventory_preserves_tree records fixture payload
  names/bytes/modification times before/after; asserts no lock/root creation and
  checks a missing destination stays absent. Expected red if inspector writes.
- Mode: focused-test. skills_list_scoped_formats_preserve_installations in output
  sibling tests checks table/JSON/NDJSON and empty installations while existing
  bundled formatting tests protect verbatim metadata/hash columns.

Keep the existing #1443 description parser and digest unchanged. Replace the
inventory module imports with those shown below and retain its canonical functions. Add installations:
Vec::new() in its record constructor and existing output test constructors. Add
this complete scoped collector/comparison implementation before the test module:

```rust
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use super::embedded::{self, EmbeddedFile};
use super::reader::Reader;
use super::{installer, reader};
use crate::cli::AgentTarget;
use crate::commands::skills::InstallScope;
use crate::error::{BzrError, Result};
use crate::output::resources::skills::{InstallationRecord, InstallationStatus, SkillRecord};
use InstallationStatus::{Foreign, Installed, Missing, Outdated};

pub(crate) fn inventory_for(
    agent: AgentTarget,
    scope: &InstallScope,
    home: Option<&Path>,
) -> Result<Vec<SkillRecord>> {
    let root = installer::selected_root(scope, home)?;
    if !root.is_absolute() {
        return Err(BzrError::input(
            "skill-list inspection requires an absolute root; use an absolute home or project path"
                .into(),
        ));
    }
    let destinations = installer::destinations_for(agent, scope, home)?;
    let mut records = inventory()?;
    for record in &mut records {
        let prefix = format!("{}/", record.name);
        let files: Vec<_> = embedded::files()
            .iter()
            .filter_map(|file| {
                file.relative_path
                    .strip_prefix(&prefix)
                    .map(|path| (path, file.bytes))
            })
            .collect();
        for destination in &destinations {
            let path = destination.path.join(&record.name);
            record.installations.push(InstallationRecord {
                layout: destination.layout.into(),
                path: path.display().to_string(),
                status: inspect(&path, &record.name, &files)?,
            });
        }
    }
    Ok(records)
}

fn inspect(path: &Path, name: &str, files: &[(&str, &[u8])]) -> Result<InstallationStatus> {
    let directory = match Reader::open(path) {
        Ok(reader) => reader,
        Err(error) if reader::is_unsafe(&error) => return Ok(Foreign),
        Err(error) if reader::is_missing(&error) => return Ok(Missing),
        Err(error) => return Err(inspection_error("open installed skill", path, &error)),
    };
    if !directory
        .metadata()
        .map_err(|error| inspection_error("read skill metadata", path, &error))?
        .is_dir()
    {
        return Ok(Foreign);
    }
    if !has_managed_sentinel(&directory, path, name)? {
        return Ok(Foreign);
    }
    compare(directory, path, files)
}

fn has_managed_sentinel(directory: &Reader, path: &Path, name: &str) -> Result<bool> {
    let sentinel_path = path.join(installer::SENTINEL);
    let sentinel = match directory
        .child(OsStr::new(installer::SENTINEL))
        .and_then(|file| file.read_limited(installer::SENTINEL_MAX_BYTES as u64 + 1))
    {
        Ok(bytes) => bytes,
        Err(error) if reader::is_unsafe(&error) || reader::is_missing(&error) => return Ok(false),
        Err(error) => {
            return Err(inspection_error(
                "read ownership sentinel",
                &sentinel_path,
                &error,
            ))
        }
    };
    Ok(sentinel.len() <= installer::SENTINEL_MAX_BYTES
        && installer::parse_sentinel(&sentinel, name))
}

struct Comparison<'a> {
    root: &'a Path,
    expected: BTreeMap<PathBuf, &'a [u8]>,
    found: BTreeSet<PathBuf>,
    different: bool,
    foreign: bool,
}

fn compare(directory: Reader, path: &Path, files: &[(&str, &[u8])]) -> Result<InstallationStatus> {
    let mut comparison = Comparison {
        root: path,
        expected: files
            .iter()
            .map(|(name, bytes)| (PathBuf::from(*name), *bytes))
            .collect(),
        found: BTreeSet::new(),
        different: false,
        foreign: false,
    };
    let mut pending = vec![(directory, PathBuf::new())];
    while let Some((directory, relative)) = pending.pop() {
        let parent_path = path.join(&relative);
        let names = directory
            .names()
            .map_err(|error| inspection_error("enumerate installed skill", &parent_path, &error))?;
        for name in names {
            if relative.as_os_str().is_empty() && name == installer::SENTINEL {
                continue;
            }
            comparison.child(&directory, relative.join(&name), &mut pending)?;
        }
    }
    Ok(if comparison.foreign {
        Foreign
    } else if comparison.different || comparison.found.len() != comparison.expected.len() {
        Outdated
    } else {
        Installed
    })
}

impl Comparison<'_> {
    fn child(
        &mut self,
        directory: &Reader,
        relative: PathBuf,
        pending: &mut Vec<(Reader, PathBuf)>,
    ) -> Result<()> {
        let path = self.root.join(&relative);
        let name = relative.file_name().ok_or_else(|| {
            BzrError::DataIntegrity(
                "inspect installed skill: directory enumeration returned an invalid child name"
                    .into(),
            )
        })?;
        let child = match directory.child(name) {
            Ok(child) => child,
            Err(error) if reader::is_unsafe(&error) => {
                self.foreign = true;
                return Ok(());
            }
            Err(error) if reader::is_missing(&error) => {
                self.different = true;
                return Ok(());
            }
            Err(error) => return Err(inspection_error("open installed payload", &path, &error)),
        };
        let metadata = child
            .metadata()
            .map_err(|error| inspection_error("read payload metadata", &path, &error))?;
        if metadata.is_dir() {
            self.different |= !self
                .expected
                .keys()
                .any(|file| file != &relative && file.starts_with(&relative));
            pending.push((child, relative));
        } else if let Some(bytes) = self.expected.get(&relative) {
            self.found.insert(relative);
            self.different |= !compare_file(&child, &path, bytes)?;
        } else {
            self.different = true;
        }
        Ok(())
    }
}

fn compare_file(file: &Reader, path: &Path, expected: &[u8]) -> Result<bool> {
    let actual = file
        .read_limited(expected.len() as u64 + 1)
        .map_err(|error| inspection_error("read installed payload", path, &error))?;
    Ok(actual == expected)
}

fn inspection_error(operation: &str, path: &Path, error: &io::Error) -> BzrError {
    BzrError::Io(io::Error::new(
        error.kind(),
        format!(
            "{operation} '{}': {error}; check filesystem access and retry inspection",
            path.display()
        ),
    ))
}
```

Move repeated imports to module scope while keeping these signatures. Format to
100 columns and keep each function under100 lines/complexity8; split the scan's
single-entry handling if clippy/structure indicates the limit is exceeded.
No behavioral compatibility path is added. Output types are:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum InstallationStatus {
    Installed,
    Outdated,
    Missing,
    Foreign,
}

impl InstallationStatus {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Installed => "installed",
            Self::Outdated => "outdated",
            Self::Missing => "missing",
            Self::Foreign => "foreign",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct InstallationRecord {
    pub layout: String,
    pub path: String,
    pub status: InstallationStatus,
}
```

Retain write_skills_list's unscoped path when every installations array is empty.
For scoped table output flatten one row per skill/installation, keeping the five
existing metadata values and appending layout/path/status. write_formatted still
owns JSON/NDJSON. Use write_table_records headers Skill, Description, Version,
Commit, SHA-256, Layout, Destination, Status. No direct print macros.

After focused green, deliberately replace one payload comparison with true,
remove unsafe classification, and swallow read errors in separate temporary
mutations; each named test must fail for its contract before restoring. Run
make test-one T=skills in the assembled Tasks1–3 unit. Do not commit until Task3
callers, closed schema and binary integration assertions agree and Clippy is green.

Complete inventory fixture additions (append to the existing sibling, preserving
its bundled-only description/hash regression cases):

```rust
use std::fs;

const INSPECTED: &[(&str, &[u8])] = &[("SKILL.md", ENTRY), ("reference/data", b"payload")];

fn managed_fixture(root: &std::path::Path) -> std::path::PathBuf {
    let target = root.join("bzr-example");
    fs::create_dir_all(target.join("reference")).unwrap();
    for (name, bytes) in INSPECTED {
        fs::write(target.join(name), bytes).unwrap();
    }
    fs::write(target.join(super::super::installer::SENTINEL),
        b"managed-by: bzr-skill\ninstalled-skill: bzr-example\nsource-version: old\nsource-commit: old\n"
    ).unwrap();
    target
}

#[test]
fn installed_inventory_compares_names_bytes_and_not_provenance() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let target = managed_fixture(&root);
    assert_eq!(
        super::inspect(&target, "bzr-example", INSPECTED).unwrap(),
        Installed
    );
    fs::write(target.join("reference/data"), b"changed").unwrap();
    assert_eq!(
        super::inspect(&target, "bzr-example", INSPECTED).unwrap(),
        Outdated
    );
    fs::write(target.join("reference/data"), b"payload").unwrap();
    fs::write(target.join("extra"), b"extra").unwrap();
    assert_eq!(
        super::inspect(&target, "bzr-example", INSPECTED).unwrap(),
        Outdated
    );
    fs::remove_file(target.join("extra")).unwrap();
    fs::remove_file(target.join("reference/data")).unwrap();
    assert_eq!(
        super::inspect(&target, "bzr-example", INSPECTED).unwrap(),
        Outdated
    );
}

#[test]
fn installed_inventory_classifies_missing_foreign_and_invalid_sentinel() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let missing = root.join("absent");
    assert_eq!(
        super::inspect(&missing, "bzr-example", INSPECTED).unwrap(),
        Missing
    );
    assert!(!missing.exists());
    let target = managed_fixture(&root);
    for sentinel in [
        b"foreign".as_slice(),
        b"managed-by: bzr-skill\ninstalled-skill: other\nsource-version: x\nsource-commit: x\n",
    ] {
        fs::write(target.join(super::super::installer::SENTINEL), sentinel).unwrap();
        assert_eq!(
            super::inspect(&target, "bzr-example", INSPECTED).unwrap(),
            Foreign
        );
    }
    fs::write(
        target.join(super::super::installer::SENTINEL),
        vec![b'x'; 16385],
    )
    .unwrap();
    assert_eq!(
        super::inspect(&target, "bzr-example", INSPECTED).unwrap(),
        Foreign
    );
    fs::remove_file(target.join(super::super::installer::SENTINEL)).unwrap();
    assert_eq!(
        super::inspect(&target, "bzr-example", INSPECTED).unwrap(),
        Foreign
    );
    fs::write(root.join("plain-file"), b"file").unwrap();
    assert_eq!(
        super::inspect(&root.join("plain-file"), "bzr-example", INSPECTED).unwrap(),
        Foreign
    );
}

#[test]
fn installed_inventory_layouts_continue_after_foreign_and_preserve_tree() {
    use crate::cli::AgentTarget;
    use crate::commands::skills::InstallScope;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let scope = InstallScope::Project(root.clone());
    let baseline = super::inventory_for(AgentTarget::All, &scope, None).unwrap();
    assert!(baseline
        .iter()
        .all(|r| r.installations.iter().all(|i| i.status == Missing)));
    assert!(!root.join(".agents").exists());
    assert!(!root.join(".claude").exists());
    let first = &baseline[0].name;
    let foreign = root.join(".agents/skills").join(first);
    fs::create_dir_all(&foreign).unwrap();
    fs::write(foreign.join("mine"), b"keep").unwrap();
    let before = fs::metadata(foreign.join("mine"))
        .unwrap()
        .modified()
        .unwrap();
    let actual = super::inventory_for(AgentTarget::All, &scope, None).unwrap();
    assert_eq!(actual[0].installations[0].layout, "agents");
    assert_eq!(actual[0].installations[0].status, Foreign);
    assert_eq!(actual[0].installations[1].layout, "claude");
    assert_eq!(actual[0].installations[1].status, Missing);
    assert!(actual
        .iter()
        .skip(1)
        .all(|r| r.installations[0].status == Missing));
    assert_eq!(fs::read(foreign.join("mine")).unwrap(), b"keep");
    assert_eq!(
        fs::metadata(foreign.join("mine"))
            .unwrap()
            .modified()
            .unwrap(),
        before
    );
    assert_eq!(fs::read_dir(foreign.parent().unwrap()).unwrap().count(), 1);
    assert!(!root.join(".claude").exists());
}

#[test]
fn installed_inventory_os_read_error_has_path_context() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("write-only-payload");
    fs::write(&path, b"payload").unwrap();
    let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
    let reader = super::super::reader::Reader::from_file(file).unwrap();
    let error = super::compare_file(&reader, &path, b"payload").unwrap_err();
    assert_eq!(error.error_type(), "io");
    let error = error.to_string();
    assert!(error.contains("read installed payload"), "{error}");
    assert!(error.contains("write-only-payload"), "{error}");
    assert!(error.contains("retry inspection"), "{error}");
}

#[cfg(unix)]
#[test]
fn installed_inventory_foreign_precedes_drift_and_errors_surface() {
    use std::os::unix::fs::{symlink, PermissionsExt as _};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let target = managed_fixture(&root);
    fs::write(target.join("SKILL.md"), b"drift").unwrap();
    symlink(root.join("absent"), target.join("z-link")).unwrap();
    assert_eq!(
        super::inspect(&target, "bzr-example", INSPECTED).unwrap(),
        Foreign
    );
    fs::remove_file(target.join("z-link")).unwrap();
    let payload = target.join("reference/data");
    fs::set_permissions(&payload, fs::Permissions::from_mode(0o000)).unwrap();
    let result = super::inspect(&target, "bzr-example", INSPECTED);
    fs::set_permissions(&payload, fs::Permissions::from_mode(0o600)).unwrap();
    let error = result.unwrap_err().to_string();
    assert!(
        error.contains("open installed payload") && error.contains("reference/data"),
        "{error}"
    );
}

#[cfg(windows)]
#[test]
fn installed_inventory_windows_share_error_surfaces() {
    use std::os::windows::fs::OpenOptionsExt as _;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let target = managed_fixture(&root);
    let payload = target.join("reference/data");
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&payload)
        .unwrap();
    let result = super::inspect(&target, "bzr-example", INSPECTED);
    drop(held);
    let error = result.unwrap_err().to_string();
    assert!(
        error.contains("open installed payload") && error.contains("data"),
        "{error}"
    );
}


fn inspection_snapshot(
    root: &std::path::Path,
) -> std::collections::BTreeMap<std::path::PathBuf, (bool, std::time::SystemTime, Vec<u8>)> {
    let mut result = std::collections::BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(path) = pending.pop() {
        let metadata = fs::symlink_metadata(&path).unwrap();
        let directory = metadata.is_dir();
        let bytes = if directory {
            Vec::new()
        } else {
            fs::read(&path).unwrap()
        };
        result.insert(
            path.strip_prefix(root).unwrap().to_path_buf(),
            (directory, metadata.modified().unwrap(), bytes),
        );
        if directory {
            for entry in fs::read_dir(&path).unwrap() {
                pending.push(entry.unwrap().path());
            }
        }
    }
    result
}

#[test]
fn installed_inventory_preserves_managed_payloads() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let target = managed_fixture(&root);
    let before = inspection_snapshot(&root);
    assert_eq!(
        super::inspect(&target, "bzr-example", INSPECTED).unwrap(),
        Installed
    );
    assert_eq!(inspection_snapshot(&root), before);
}

#[cfg(unix)]
#[test]
fn installed_inventory_root_sentinel_and_payload_links_are_foreign() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let target = managed_fixture(&root);
    symlink(&target, root.join("linked-target")).unwrap();
    assert_eq!(
        super::inspect(&root.join("linked-target"), "bzr-example", INSPECTED).unwrap(),
        Foreign
    );
    let sentinel = target.join(super::super::installer::SENTINEL);
    let original = fs::read(&sentinel).unwrap();
    fs::write(root.join("outside-sentinel"), &original).unwrap();
    fs::remove_file(&sentinel).unwrap();
    symlink(root.join("outside-sentinel"), &sentinel).unwrap();
    assert_eq!(
        super::inspect(&target, "bzr-example", INSPECTED).unwrap(),
        Foreign
    );
    fs::remove_file(&sentinel).unwrap();
    fs::write(&sentinel, original).unwrap();
    fs::write(root.join("outside-payload"), b"payload").unwrap();
    fs::remove_file(target.join("reference/data")).unwrap();
    symlink(root.join("outside-payload"), target.join("reference/data")).unwrap();
    assert_eq!(
        super::inspect(&target, "bzr-example", INSPECTED).unwrap(),
        Foreign
    );
    assert_eq!(fs::read(root.join("outside-payload")).unwrap(), b"payload");
}

#[test]
fn installed_inventory_directory_shape_is_content() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let target = managed_fixture(&root);
    fs::create_dir(target.join("extra-empty")).unwrap();
    assert_eq!(
        super::inspect(&target, "bzr-example", INSPECTED).unwrap(),
        Outdated
    );
    fs::remove_dir(target.join("extra-empty")).unwrap();
    fs::remove_file(target.join("reference/data")).unwrap();
    fs::create_dir(target.join("reference/data")).unwrap();
    assert_eq!(
        super::inspect(&target, "bzr-example", INSPECTED).unwrap(),
        Outdated
    );
}
```

Additional state cases modify only files created by the same fixture: empty extra
directory; expected directory replaced by file; expected file replaced by directory;
BOM/CRLF valid sentinel; sentinel link; root component link; missing sentinel and
oversized sentinel. Use platform-specific symlink/junction fixtures under each
supported OS, never real installation or credential roots. Restore permissions
before assertions so fixture cleanup remains reliable after a failure.

## Task 3: command, parser, output and schema companions

Modifies src/cli/{skills,mod,skills_tests}.rs, src/commands/{skills,skills_tests,
schema_tests}.rs, tests/integration.rs, src/output/{mod,resources/skills,resources/skills_tests}.rs,
schemas/skills-list.json and the enumerated direct schema-version consumers.
Covers C1/C2 and preserves #1443 unscoped isolation.

Interfaces: SkillsAction::List(SkillsListArgs); derive Debug, Default, Args for
SkillsListArgs. Re-export SkillsListArgs from cli/mod.rs with current skill types.
Change only the list arm in execute_with_resolvers; install arm and its resolver
path remain as they are. The exact CLI argument struct and command handler are:

```rust
#[derive(Debug, Default, Args)]
pub(crate) struct SkillsListArgs {
    /// Inspect this agent layout; requires one explicit scope.
    #[arg(long, value_enum, requires = "list_scope")]
    pub agent: Option<AgentTarget>,
    /// Inspect global installations without creating directories.
    #[arg(
        long,
        requires = "agent",
        conflicts_with = "project",
        group = "list_scope"
    )]
    pub global: bool,
    /// Inspect installations below this project without following links.
    #[arg(
        long,
        value_name = "PATH",
        requires = "agent",
        conflicts_with = "global",
        group = "list_scope"
    )]
    pub project: Option<PathBuf>,
}

fn execute_list_with_resolvers<C, H>(
    args: &SkillsListArgs,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
    resolvers: (C, H),
) -> Result<()>
where
    C: FnOnce() -> std::io::Result<PathBuf>,
    H: FnOnce() -> Option<PathBuf>,
{
    let records = if args.agent.is_none() && !args.global && args.project.is_none() {
        crate::skills::inventory::inventory()?
    } else {
        let agent = args.agent.ok_or_else(invalid_list_scope)?;
        if args.global == args.project.is_some() {
            return Err(invalid_list_scope());
        }
        let (current_dir, home_dir) = resolvers;
        let home = if args.global {
            Some(home_dir().ok_or_else(|| {
                BzrError::input(
                    "global skill inspection requires a home directory; set HOME".into(),
                )
            })?)
        } else {
            None
        };
        let scope = if args.global {
            InstallScope::Global
        } else {
            let project = args.project.as_ref().ok_or_else(invalid_list_scope)?;
            let project = if project.is_absolute() {
                project.clone()
            } else {
                current_dir()
                    .map_err(|error| {
                        BzrError::input(format!(
                            "resolve skill-list project '{}': {error}; \
                             use an absolute --project path",
                            project.display()
                        ))
                    })?
                    .join(project)
            };
            InstallScope::Project(project)
        };
        crate::skills::inventory::inventory_for(agent, &scope, home.as_deref())?
    };
    write_skills_list(&records, ctx.format(), w.table_width(), w.out);
    Ok(())
}

fn invalid_list_scope() -> BzrError {
    BzrError::input("choose --agent and exactly one of --global or --project <PATH>".into())
}
```

Replace the list arm with execute_list_with_resolvers(args,ctx,w,resolvers). Update
list help and the docs Command Tree to show the paired flags and examples,
the four statuses, no writes/locks,
no link traversal and observational concurrency. Preserve install documentation.
The scoped table's complete writer closure is:

```rust
write_formatted(records, format, out, |records, out| {
    let scoped = records
        .iter()
        .any(|record| !record.installations.is_empty());
    let mut rows = Vec::new();
    for record in records {
        let fields = vec![
            record.name.clone(),
            record.description.clone(),
            record.source_version.clone(),
            record.source_commit.clone(),
            record.sha256.clone(),
        ];
        if scoped {
            for installation in &record.installations {
                let mut row = fields.clone();
                row.extend([
                    installation.layout.clone(),
                    installation.path.clone(),
                    installation.status.as_str().into(),
                ]);
                rows.push(row);
            }
        } else {
            rows.push(fields);
        }
    }
    let headers = if scoped {
        vec![
            "Skill",
            "Description",
            "Version",
            "Commit",
            "SHA-256",
            "Layout",
            "Destination",
            "Status",
        ]
    } else {
        vec!["Skill", "Description", "Version", "Commit", "SHA-256"]
    };
    write_table_records(&headers, rows, table_width, out);
});
```

Schema properties and required array gain:

```json
"installations": {
  "type": "array",
  "items": {
    "type": "object",
    "properties": {
      "layout": {"type": "string", "enum": ["agents", "claude"]},
      "path": {"type": "string", "minLength": 1},
      "status": {"type": "string", "enum": ["installed", "outdated", "missing", "foreign"]}
    },
    "required": ["layout", "path", "status"],
    "additionalProperties": false
  }
}
```

Verification:
- Mode: focused-test. skills_list_accepts_paired_inspection_arguments enumerates
  five agents with each scope; rejects either scope alone, agent alone and both
  scopes. Existing unscoped parser assertion remains. Expected red under old
  argument-free List; green make test-one T=skills_list.
- Mode: focused-test. existing skills_list_never_calls_installation_or_root_resolvers
  uses List(Default::default()) and still panics if any resolver/install runs.
  New skills_list_resolves_only_selected_root supplies failing unused resolvers
  for absolute project/global and checks only the required resolver is called.
  Relative project path is checked against injected cwd without canonicalize.
  Expected red if canonicalize/fallback/home/config/install is introduced;
  green make test-one T=skills_list.
- Mode: focused-test. skills_list_scoped_formats_preserve_installations constructs
  records containing installed/outdated/missing/foreign and asserts exact JSON,
  NDJSON equality and table layout/path/status. Expected red if fields vanish;
  green make test-one T=skills_list.
- Mode: focused-test. skill_inventory_schema_enforces_fields_hash_and_commit adds
  installations:[] to the valid sample, adds installations to required fields and
  changes its extra-property probe to unknown_property. New installation_schema
  checks each status/layout, required/extra fields, empty path, null/wrong types,
  invalid status/layout and current compiled inventory. Expected red with old
  schema; green make test-one T=skill_inventory_schema.
- Mode: focused-test. existing schema version assertions validate4.0.12. Replace
  4.0.11 with4.0.12 only in src/output/mod.rs, src/commands/schema_tests.rs,
  README.md, docs/bzr-cli.md, reference/{commands.md,json-recipes.md}, functional
  phases08-bugs,08e-bugs-restricted-access,18a-json-envelope,18c-skills-install,
  18d-dependency-analysis. No historical specs/ADRs or unrelated versions change.
  tests/integration.rs changes the existing unscoped assertion from five to six
  fields and requires installations == []; preserve its exact LLVM_PROFILE_FILE
  forwarding and strict directory snapshot. Focused green: make test-one T=skills_list_binary.
  Scope-specific structural proof is make test-one T=schema and phase18c.
- Mode: task-test-not-applicable. Human-readable explanation of statuses,
  concurrency and read-only ownership in docs/bzr-cli.md/README.md/reference prose
  has no executable prose consumer. Do not add wording snapshots. The embedded
  commands.yml registry is structural and covered by make skills-test.

Before changing production, extend the relevant tests and observe the first run.
After green, mutation-check selector pairing, resolver isolation, installation
serialization and schema enum closure separately. Restore exact bytes and rerun
focused tests, then make check-commit and make lint before committing.

## Task 4: native Windows gate, credentialless functional path and delivery

Modifies .github/workflows/ci.yml existing windows-cross-check job only;
tests/functional/phases/18c-skills-install.sh; docs/bzr-cli.md; README.md;
content/skills/bzr-reference/reference/{commands.md,commands.yml,json-recipes.md}.
Uses schema version companions from Task3, without changing guards or permissions.
No tools/http-diagnostics/policy.tsv edit is currently needed: inspected source
inventory covers client/xmlrpc/http/auth/user/error, not the new skills readers.
If the actual unchanged guard reports a required in-surface record, add only its
exact observed operation with a local-filesystem/no-secret rationale.

Verification:
- Mode: focused-test. Native Windows reader/inventory filters and presence checks
  must fail when either expected module/test is absent, then pass on the candidate.
  Validate workflow with actionlint and zizmor .github/workflows/ci.yml; run actual
  Windows CI, not a local Unix substitute for platform execution.
- Mode: focused-test. Extend phase18c after bundled tests with isolated synthetic
  project/global roots. Use credentialless run_bzr/run_bzr_raw and fixture install
  command only for setup. Assert matching copies installed; changed bytes outdated;
  remove one fixture target for missing; invalid sentinel foreign with other records
  still present; compare snapshot bytes/names before/after. Preserve missing root,
  verify JSON/NDJSON/table fields and selector errors. Expected red under old List
  before implementation, green full make functional-test-all on all three versions.
- Mode: focused-test. Existing canonical digest/description phase18c assertions
  continue unchanged except required installations:[] and envelope4.0.12. They
  independently frame/hash packaged bytes. Expected red if metadata or digest
  changes; package drift/embedded guide changes run make skills-test as well.

The complete native Windows step added after native library test compilation is:

```yaml
      - name: Test native read-only skill inspection
        shell: pwsh
        run: |
          $listed = cargo test --locked --features test-helpers --lib -- --list
          if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
          $expected = @(
            "skills::reader::tests::reader_reads_bounded_payload_from_physical_root",
            "skills::reader::tests::reader_propagates_os_read_error",
            "skills::reader::tests::reader_enumeration_failure_is_not_absence",
            "skills::reader::tests::reader_windows_missing_lookup_errors_are_specific",
            "skills::reader::tests::reader_windows_inventory_continues_after_reparse",
            "skills::reader::tests::reader_windows_managed_reparse_is_foreign",
            "skills::reader::tests::reader_windows_rejects_reparse_and_replacement",
            "skills::reader::tests::reader_windows_held_root_ignores_in_place_reparse",
            "skills::reader::tests::reader_windows_rejects_malformed_directory_records",
            "skills::inventory::tests::installed_inventory_compares_names_bytes_and_not_provenance",
            "skills::inventory::tests::installed_inventory_windows_share_error_surfaces",
            "skills::inventory::tests::installed_inventory_os_read_error_has_path_context"
          )
          foreach ($test in $expected) {
            if ($listed -cnotcontains "${test}: test") {
              throw "Missing read-only skill inspection test: $test"
            }
          }
          $proofCases = @(
            @{
              Source = "src/skills/reader.rs"
              Anchor = "code == Some(ERROR_PATH_NOT_FOUND.cast_signed())"
              Replacement = "code == Some(ERROR_PATH_NOT_FOUND.cast_signed()) || code == Some(53)"
              Test = "skills::reader::tests::reader_windows_missing_lookup_errors_are_specific"
            },
            @{
              Source = "src/skills/inventory.rs"
              Anchor = "self.foreign = true;"
              Replacement = "self.different = true;"
              Test = "skills::reader::tests::reader_windows_managed_reparse_is_foreign"
            }
          )
          $proofIndex = 0
          foreach ($case in $proofCases) {
            $source = Join-Path $PWD $case.Source
            $original = [IO.File]::ReadAllText($source)
            $mutated = $original.Replace($case.Anchor, $case.Replacement)
            if ($mutated -eq $original) { throw "Missing inspection mutation anchor" }
            $proofOut = Join-Path $env:RUNNER_TEMP "bzr-reader-$proofIndex.out"
            $proofErr = Join-Path $env:RUNNER_TEMP "bzr-reader-$proofIndex.err"
            $testName = $case.Test
            $proofArgs = @(
              "test", "--locked", "--features", "test-helpers", "--lib",
              $testName, "--quiet", "--", "--exact", "--include-ignored"
            )
            try {
              [IO.File]::WriteAllText($source, $mutated, [Text.UTF8Encoding]::new($false))
              $proof = Start-Process -FilePath (Get-Command cargo).Source `
                -ArgumentList $proofArgs -WorkingDirectory $PWD.Path -NoNewWindow `
                -Wait -PassThru -RedirectStandardOutput $proofOut -RedirectStandardError $proofErr
            } finally {
              [IO.File]::WriteAllText($source, $original, [Text.UTF8Encoding]::new($false))
            }
            $proofText = [IO.File]::ReadAllText($proofOut)
            if ($proof.ExitCode -ne 101 -or -not $proofText.Contains("$testName --- FAILED")) {
              throw "Inspection test did not reject its controlled mutation: $testName"
            }
            Write-Output "Inspection regression test rejected its controlled mutation: $testName"
            $proofIndex += 1
          }
          cargo test --locked --features test-helpers --lib skills::reader --quiet -- --include-ignored
          if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
          cargo test --locked --features test-helpers --lib skills::inventory --quiet -- --include-ignored
          if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
```

Before any VM/matrix run request the root reservation and private-image identity.
Record exact tested tree/binary commit. Run the existing harness without real
keychain/credentials or an external Bugzilla instance. Tests only touch fixtures
they create. Preserve LLVM_PROFILE_FILE in isolated child environments and retain
existing D268 proof; do not clear inherited coverage output silently.

Integration: after all tasks, run sequential make check-commit, make lint and
make skills-test. Run full matrix with granted VM reservation; do not repeat
expensive full gates solely for unchanged docs. Review source, diff complexity,
API names, tests then performance. Archive/remove this transient plan, check links,
and commit removal before first whole-branch review. Request root reviewer grant;
use clean committed snapshot and ordered design hashes for design review; later
review exact authored candidate and security-sensitive reader paths. Up to five
branch passes total only while findings strictly decline; do not declare exhausted
budget clean. Dispel changes require exact-head review again. Coordinate integration
after #1447 with root before final review. Publish only after green verified
checks/reviews and complete claim gates; hand off PR with no merge.

Rollback/cleanup: restore only temporary mutations made by this task; fixtures
clean temp state; keep the external branch/worktree at author handoff. Do not
prune/remove another allocation. Specs/ADR remain durable, ADR index is root-owned.

## Complete reader fixture code

Create reader_tests.rs with this code (the OS-read test in Task1 is included):

```rust
#![expect(clippy::unwrap_used)]

use super::{is_unsafe, Reader};
use std::ffi::OsStr;
use std::fs;

#[test]
fn reader_reads_bounded_payload_from_physical_root() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::write(root.join("payload"), b"abcdef").unwrap();
    let reader = Reader::open(&root).unwrap();
    assert!(reader.metadata().unwrap().is_dir());
    assert_eq!(reader.names().unwrap(), vec![OsStr::new("payload")]);
    assert_eq!(
        reader
            .child(OsStr::new("payload"))
            .unwrap()
            .read_limited(4)
            .unwrap(),
        b"abcd"
    );
    assert!(is_unsafe(&reader.read_limited(1).unwrap_err()));
    assert!(reader.child(OsStr::new("two/components")).is_err());
    assert!(Reader::open(std::path::Path::new("relative")).is_err());
}

#[test]
fn reader_errors_preserve_missing_paths() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let reader = Reader::open(&root).unwrap();
    assert_eq!(
        reader.child(OsStr::new("missing")).err().unwrap().kind(),
        std::io::ErrorKind::NotFound
    );
}

#[test]
fn reader_propagates_os_read_error() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("write-only");
    fs::write(&path, b"payload").unwrap();
    let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
    let reader = Reader::checked(file).unwrap();
    let error = reader.read_limited(8).unwrap_err();
    assert!(!is_unsafe(&error));
    assert_ne!(error.kind(), std::io::ErrorKind::NotFound);
}

#[cfg(unix)]
#[test]
fn reader_rejects_links_and_replacement() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir(root.join("held")).unwrap();
    fs::create_dir(root.join("other")).unwrap();
    fs::write(root.join("held/payload"), b"inside").unwrap();
    fs::write(root.join("other/payload"), b"outside").unwrap();
    fs::write(root.join("other/outside-only"), b"outside").unwrap();
    let held = Reader::open(&root.join("held")).unwrap();
    fs::rename(root.join("held"), root.join("original")).unwrap();
    symlink(root.join("other"), root.join("held")).unwrap();
    assert!(is_unsafe(
        &Reader::open(&root.join("held/payload")).err().unwrap()
    ));
    assert_eq!(held.names().unwrap(), vec![OsStr::new("payload")]);
    assert_eq!(
        held.child(OsStr::new("payload"))
            .unwrap()
            .read_limited(8)
            .unwrap(),
        b"inside"
    );
    symlink(root.join("other/payload"), root.join("leaf")).unwrap();
    assert!(is_unsafe(&Reader::open(&root.join("leaf")).err().unwrap()));
}

#[cfg(unix)]
#[test]
fn reader_rejects_special_entries_without_reading() {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt as _;
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let fifo = CString::new(root.join("fifo").as_os_str().as_bytes()).unwrap();
    // SAFETY: CString is NUL-terminated and lives through this local fixture call.
    let result = unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) };
    assert_eq!(
        result,
        0,
        "FIFO fixture: {}",
        std::io::Error::last_os_error()
    );
    let socket_path = root.join("s");
    assert!(
        socket_path.as_os_str().as_bytes().len() < 104,
        "socket fixture requires a shorter TMPDIR"
    );
    let socket = std::os::unix::net::UnixListener::bind(socket_path).unwrap();
    let reader = Reader::open(&root).unwrap();
    for name in ["fifo", "s"] {
        assert!(is_unsafe(&reader.child(OsStr::new(name)).err().unwrap()));
    }
    drop(socket);
}

#[cfg(windows)]
fn set_junction(target: &std::path::Path, link: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::fs::OpenOptionsExt as _;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_WRITE,
    };
    let printed: Vec<u16> = target.as_os_str().encode_wide().collect();
    let suffix = printed.strip_prefix(&[92, 92, 63, 92]).unwrap_or(&printed);
    let mut substitute = vec![92, 63, 63, 92];
    substitute.extend(suffix);
    let substitute_bytes = u16::try_from(substitute.len() * 2).unwrap();
    let print_bytes = u16::try_from(printed.len() * 2).unwrap();
    let print_offset = substitute_bytes + 2;
    let data_length = 8 + print_offset + print_bytes + 2;
    let mut data = Vec::new();
    data.extend(0xa000_0003_u32.to_le_bytes());
    for word in [
        data_length,
        0,
        0,
        substitute_bytes,
        print_offset,
        print_bytes,
    ] {
        data.extend(word.to_le_bytes());
    }
    for word in substitute.into_iter().chain([0]).chain(printed).chain([0]) {
        data.extend(word.to_le_bytes());
    }
    let file = fs::OpenOptions::new()
        .access_mode(FILE_GENERIC_WRITE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(link)
        .unwrap();
    ioctl(&file, 0x0009_00a4, &data, &mut []);
}

#[cfg(windows)]
fn ioctl(file: &fs::File, control: u32, input: &[u8], output: &mut [u8]) -> u32 {
    use std::os::windows::io::AsRawHandle as _;
    let mut written = 0;
    // SAFETY: initialized synchronous buffers remain alive for their checked lengths.
    let success = unsafe {
        windows_sys::Win32::System::IO::DeviceIoControl(
            file.as_raw_handle(),
            control,
            input.as_ptr().cast(),
            u32::try_from(input.len()).unwrap(),
            output.as_mut_ptr().cast(),
            u32::try_from(output.len()).unwrap(),
            &raw mut written,
            std::ptr::null_mut(),
        )
    };
    assert_ne!(
        success,
        0,
        "reparse fixture: {}",
        std::io::Error::last_os_error()
    );
    written
}

#[cfg(windows)]
#[test]
fn reader_windows_rejects_reparse_and_replacement() {
    assert!(super::platform::validate_root(std::path::Path::new(r"\\.\pipe\")).is_err());
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir(root.join("held")).unwrap();
    fs::create_dir(root.join("other")).unwrap();
    fs::write(root.join("held/payload"), b"inside").unwrap();
    fs::write(root.join("other/payload"), b"outside").unwrap();
    fs::write(root.join("other/outside-only"), b"outside").unwrap();
    let held = Reader::open(&root.join("held")).unwrap();
    fs::rename(root.join("held"), root.join("original")).unwrap();
    fs::create_dir(root.join("held")).unwrap();
    set_junction(&root.join("other"), &root.join("held"));
    assert!(is_unsafe(
        &Reader::open(&root.join("held/payload")).err().unwrap()
    ));
    assert_eq!(held.names().unwrap(), vec![OsStr::new("payload")]);
    assert_eq!(
        held.child(OsStr::new("payload"))
            .unwrap()
            .read_limited(8)
            .unwrap(),
        b"inside"
    );
}

#[cfg(windows)]
#[test]
fn reader_windows_held_root_ignores_in_place_reparse() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir(root.join("held")).unwrap();
    fs::create_dir(root.join("other")).unwrap();
    fs::write(root.join("other/payload"), b"outside").unwrap();
    fs::write(root.join("other/outside-only"), b"outside").unwrap();
    let held = Reader::open(&root.join("held")).unwrap();
    set_junction(&root.join("other"), &root.join("held"));
    assert!(held.names().unwrap().is_empty());
    assert!(held.child(OsStr::new("payload")).is_err());
    assert!(Reader::open(&root.join("held/payload")).is_err());
    assert_eq!(fs::read(root.join("other/payload")).unwrap(), b"outside");
}

#[cfg(windows)]
#[test]
fn reader_windows_rejects_malformed_directory_records() {
    use windows_sys::Win32::Storage::FileSystem::FILE_ID_BOTH_DIR_INFO;
    assert!(super::platform::directory_entry(&[], 0).is_err());
    for (length, next) in [(1, 0), (65536, 0), (2, 1), (2, 65536)] {
        let mut record = FILE_ID_BOTH_DIR_INFO::default();
        record.FileNameLength = length;
        record.NextEntryOffset = next;
        record.FileName[0] = u16::from(b'a');
        let mut buffer = vec![0u64; 32];
        // SAFETY: initialized aligned storage holds the complete fixture structure.
        unsafe {
            buffer
                .as_mut_ptr()
                .cast::<FILE_ID_BOTH_DIR_INFO>()
                .write(record);
        }
        assert!(super::platform::directory_entry(&buffer, 0).is_err());
    }
}
```

## Complete companion test additions

Append these cases to the named sibling tests, adapting existing imports only.
The parser's existing unscoped case still rejects incomplete selector combinations.

src/cli/skills_tests.rs:

```rust
#[test]
fn skills_list_accepts_paired_inspection_arguments() {
    for agent in ["standard", "bob", "codex", "claude", "all"] {
        for scope in [vec!["--global"], vec!["--project", "."]] {
            let mut args = vec!["bzr", "skills", "list", "--agent", agent];
            args.extend(scope);
            assert!(Cli::try_parse_from(args).is_ok());
        }
    }
    assert!(Cli::try_parse_from([
        "bzr",
        "skills",
        "list",
        "--agent",
        "all",
        "--global",
        "--project",
        "."
    ])
    .is_err());
}
```

src/commands/skills_tests.rs:

```rust
#[test]
fn skills_list_resolves_only_selected_root() {
    use crate::cli::{SkillsAction, SkillsListArgs};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let context =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None);
    let mut io = crate::test_helpers::CapturedIo::new();
    let absolute = SkillsListArgs {
        agent: Some(AgentTarget::All),
        global: false,
        project: Some(root.clone()),
    };
    super::execute_with_resolvers(
        &SkillsAction::List(absolute),
        &context,
        &mut io.writers(),
        |_| panic!("list must not install"),
        (
            || panic!("absolute project must not resolve cwd"),
            || panic!("project must not resolve home"),
        ),
    )
    .unwrap();
    let records = crate::test_helpers::json_envelope_data(io.out_str());
    assert!(records[0]["installations"][0]["path"]
        .as_str()
        .unwrap()
        .starts_with(root.to_str().unwrap()));
    let global = SkillsListArgs {
        agent: Some(AgentTarget::Codex),
        global: true,
        project: None,
    };
    let mut io = crate::test_helpers::CapturedIo::new();
    super::execute_with_resolvers(
        &SkillsAction::List(global),
        &context,
        &mut io.writers(),
        |_| panic!("list must not install"),
        (
            || panic!("global must not resolve cwd"),
            || Some(root.clone()),
        ),
    )
    .unwrap();
    let relative = SkillsListArgs {
        agent: Some(AgentTarget::Codex),
        global: false,
        project: Some(PathBuf::from("missing-project")),
    };
    let mut io = crate::test_helpers::CapturedIo::new();
    super::execute_with_resolvers(
        &SkillsAction::List(relative),
        &context,
        &mut io.writers(),
        |_| panic!("list must not install"),
        (
            || Ok(root.clone()),
            || panic!("project must not resolve home"),
        ),
    )
    .unwrap();
    let records = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(records[0]["installations"][0]["status"], "missing");
    assert!(!root.join("missing-project").exists());
}

#[test]
fn skills_list_input_errors_preserve_roots_and_context() {
    use crate::cli::{SkillsAction, SkillsListArgs};
    let context =
        crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None);
    for args in [
        SkillsListArgs {
            agent: None,
            global: true,
            project: None,
        },
        SkillsListArgs {
            agent: Some(AgentTarget::All),
            global: false,
            project: None,
        },
        SkillsListArgs {
            agent: Some(AgentTarget::All),
            global: true,
            project: Some(PathBuf::from("project")),
        },
    ] {
        let mut io = crate::test_helpers::CapturedIo::new();
        let error = super::execute_with_resolvers(
            &SkillsAction::List(args),
            &context,
            &mut io.writers(),
            |_| panic!("must not install"),
            (
                || panic!("invalid selectors must not resolve cwd"),
                || panic!("invalid selectors must not resolve home"),
            ),
        )
        .unwrap_err();
        assert_eq!(error.error_type(), "input");
        assert!(io.out_str().is_empty() && io.err_str().is_empty());
    }
    for home in [None, Some(PathBuf::from("relative-home"))] {
        let mut io = crate::test_helpers::CapturedIo::new();
        let args = SkillsListArgs {
            agent: Some(AgentTarget::All),
            global: true,
            project: None,
        };
        let error = super::execute_with_resolvers(
            &SkillsAction::List(args),
            &context,
            &mut io.writers(),
            |_| panic!("must not install"),
            (|| panic!("global must not resolve cwd"), || home),
        )
        .unwrap_err();
        assert_eq!(error.error_type(), "input");
    }
    let mut io = crate::test_helpers::CapturedIo::new();
    let args = SkillsListArgs {
        agent: Some(AgentTarget::All),
        global: false,
        project: Some(PathBuf::from("relative-project")),
    };
    let error = super::execute_with_resolvers(
        &SkillsAction::List(args),
        &context,
        &mut io.writers(),
        |_| panic!("must not install"),
        (
            || {
                Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "fixture cwd error",
                ))
            },
            || panic!("project must not resolve home"),
        ),
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("relative-project") && error.contains("absolute --project"),
        "{error}"
    );
}
```

src/output/resources/skills_tests.rs:

```rust
#[test]
fn skills_list_scoped_formats_preserve_installations() {
    use super::{write_skills_list, InstallationRecord, InstallationStatus, SkillRecord};
    let records: Vec<_> = [
        InstallationStatus::Installed,
        InstallationStatus::Outdated,
        InstallationStatus::Missing,
        InstallationStatus::Foreign,
    ]
    .into_iter()
    .map(|status| SkillRecord {
        name: "bzr-example".into(),
        description: "Example".into(),
        source_version: "0.11.1-dev".into(),
        source_commit: "unknown".into(),
        sha256: "a".repeat(64),
        installations: vec![InstallationRecord {
            layout: "agents".into(),
            path: "/fixture/.agents/skills/bzr-example".into(),
            status,
        }],
    })
    .collect();
    let expected: Vec<_> = ["installed", "outdated", "missing", "foreign"]
        .into_iter()
        .map(|status| {
            serde_json::json!({
                "name":"bzr-example", "description":"Example",
                "source_version":"0.11.1-dev", "source_commit":"unknown",
                "sha256":"a".repeat(64),
                "installations":[{"layout":"agents",
                    "path":"/fixture/.agents/skills/bzr-example", "status":status}]
            })
        })
        .collect();
    let expected = serde_json::to_value(expected).unwrap();
    let mut json = Vec::new();
    write_skills_list(&records, OutputFormat::Json, None, &mut json);
    assert_eq!(
        crate::test_helpers::json_envelope_data(&String::from_utf8(json).unwrap()),
        expected
    );
    let mut ndjson = Vec::new();
    write_skills_list(&records, OutputFormat::Ndjson, None, &mut ndjson);
    let ndjson = String::from_utf8(ndjson).unwrap();
    let actual: Vec<serde_json::Value> = ndjson
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(serde_json::to_value(actual).unwrap(), expected);
    let mut table = Vec::new();
    write_skills_list(&records, OutputFormat::Table, None, &mut table);
    let table = String::from_utf8(table).unwrap();
    for field in [
        "Layout",
        "Destination",
        "Status",
        "agents",
        "installed",
        "outdated",
        "missing",
        "foreign",
        "/fixture/.agents/skills/bzr-example",
    ] {
        assert!(table.contains(field), "{table}");
    }
}
```

src/commands/schema_tests.rs:

```rust
#[test]
fn skill_inventory_schema_enforces_installations() {
    let mut record =
        serde_json::to_value(crate::skills::inventory::inventory().unwrap().remove(0)).unwrap();
    for layout in ["agents", "claude"] {
        for status in ["installed", "outdated", "missing", "foreign"] {
            record["installations"] = json!([{"layout":layout,"path":"/fixture/skill",
                "status":status}]);
            assert!(schema_accepts("skills-list", &record), "{record}");
        }
    }
    for (field, bad) in [
        ("layout", json!("codex")),
        ("path", json!("")),
        ("status", json!("unknown")),
        ("status", json!(null)),
        ("extra", json!(true)),
    ] {
        let mut invalid = record.clone();
        invalid["installations"][0][field] = bad;
        assert!(!schema_accepts("skills-list", &invalid), "{invalid}");
    }
    for field in ["layout", "path", "status"] {
        let mut invalid = record.clone();
        invalid["installations"][0]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(!schema_accepts("skills-list", &invalid));
    }
    for value in [json!(null), json!({}), json!([null]), json!([1])] {
        record["installations"] = value;
        assert!(!schema_accepts("skills-list", &record));
    }
}
```

## Complete functional additions

After the bundled checks in phase18c add the following; the outer harness owns
set -euo pipefail and cleanup. Its existing snapshot hash/description assertion
also requires the installations key and checks its value equals [].

```bash
_SK_INSPECT="$FUNC_CONFIG_DIR/skills-inspect"
mkdir "$_SK_INSPECT"
_SK_INSPECT=$(cd "$_SK_INSPECT" && pwd -P)
run_bzr skills install --agent all --project "$_SK_INSPECT"
if ! assert_success; then
  test_fail "prepare isolated installed-skill inspection fixtures"
fi

_SK_MATCHED="$FUNC_CONFIG_DIR/skills-inspect-matched.json"
test_begin "skills-list-scoped-matching-content" "scoped list compares installed content"
BZR_API_KEY='' run_bzr --config "$FUNC_CONFIG_DIR/no-such-config" \
  skills list --agent all --project "$_SK_INSPECT"
if assert_success && assert_stderr_empty && \
  jq -e 'length > 0 and all(.[]; (.installations | length) == 2 and
    all(.installations[]; .status == "installed"))' "$BZR_STDOUT"; then
  cp "$BZR_STDOUT" "$_SK_MATCHED"
  test_pass
else
  test_fail "scoped list did not identify matching fixture payloads"
fi

printf 'foreign\n' >"$_SK_INSPECT/.agents/skills/bzr-bulk-triage/.bzr-skill-managed"
printf 'changed\n' >"$_SK_INSPECT/.agents/skills/bzr-dependency-analysis/SKILL.md"
python3 -I - "$_SK_INSPECT/.agents/skills/bzr-dry-run-confirm" <<'SKREMOVE'
from pathlib import Path
import shutil
import sys
shutil.rmtree(Path(sys.argv[1]))
SKREMOVE

_sk_inspection_snapshot() {
  python3 -I - "$_SK_INSPECT" "$1" <<'SKSNAP'
import hashlib
import json
from pathlib import Path
import sys
root = Path(sys.argv[1])
result = []
for path in sorted(root.rglob("*")):
    item = [path.relative_to(root).as_posix(), path.stat().st_mtime_ns]
    if path.is_file():
        item.append(hashlib.sha256(path.read_bytes()).hexdigest())
    result.append(item)
Path(sys.argv[2]).write_text(json.dumps(result), encoding="utf-8")
SKSNAP
}
_sk_inspection_snapshot "$FUNC_CONFIG_DIR/skills-inspect-before.json"

test_begin "skills-list-scoped-four-statuses-no-writes" "scoped list reports foreign and drift"
BZR_API_KEY='' run_bzr --config "$FUNC_CONFIG_DIR/no-such-config" \
  skills list --agent all --project "$_SK_INSPECT"
_sk_inspection_snapshot "$FUNC_CONFIG_DIR/skills-inspect-after.json"
if assert_success && assert_stderr_empty && \
  jq -e '[.[] | .installations[].status] | unique ==
    ["foreign","installed","missing","outdated"]' "$BZR_STDOUT" && \
  cmp "$FUNC_CONFIG_DIR/skills-inspect-before.json" "$FUNC_CONFIG_DIR/skills-inspect-after.json"; then
  cp "$BZR_STDOUT" "$FUNC_CONFIG_DIR/skills-inspect-observed.json"
  test_pass
else
  test_fail "scoped list omitted a status or changed its fixture roots"
fi

test_begin "skills-list-scoped-ndjson-and-table" "scoped list preserves output formats"
run_bzr_raw --output ndjson skills list --agent all --project "$_SK_INSPECT"
if assert_success && assert_stderr_empty && \
  jq -se --slurpfile expected "$FUNC_CONFIG_DIR/skills-inspect-observed.json" \
    '. == $expected[0]' "$BZR_STDOUT_RAW"; then
  run_bzr_raw --output table skills list --agent all --project "$_SK_INSPECT"
  if assert_success && assert_stderr_empty && grep -q 'foreign' "$BZR_STDOUT" && \
    grep -q 'outdated' "$BZR_STDOUT" && grep -q 'Destination' "$BZR_STDOUT"; then
    test_pass
  else
    test_fail "scoped table omitted installation observations"
  fi
else
  test_fail "scoped NDJSON differs from JSON records"
fi

test_begin "skills-list-scoped-global-missing-and-selector-errors" "scoped list preserves missing roots"
HOME="$_SK_INSPECT" BZR_API_KEY='' run_bzr skills list --agent claude --global
if assert_success && assert_stderr_empty && \
  jq -e 'all(.[]; .installations[0].layout == "claude" and
    .installations[0].status == "installed")' "$BZR_STDOUT"; then
  run_bzr skills list --agent all --project "$_SK_INSPECT/missing-root"
  if assert_success && [[ ! -e "$_SK_INSPECT/missing-root" ]] && \
    jq -e 'all(.[]; all(.installations[]; .status == "missing"))' "$BZR_STDOUT"; then
    run_bzr_raw skills list --agent all
    if assert_exit_code 2; then test_pass
    else test_fail "incomplete selectors were accepted"; fi
  else test_fail "missing inspection root was created or misreported"; fi
else test_fail "global inspection did not use the isolated HOME"; fi
unset _SK_INSPECT _SK_MATCHED
unset -f _sk_inspection_snapshot
```

The functional code uses only synthetic roots created by this phase. Existing
run_bzr helpers separate JSON envelope/data and status/output as confirmed in
lib.sh; no server configuration, credentials or network setup is required by list.
Formatting follows shfmt -i2. Functional IDs are unique and checked by the existing
guard, not an added whitelist. Do not use the fixture install command as inspection.

## Error-classification and enumeration regression additions

Append these exact cases to reader_tests.rs. Only child lookup errors are tagged
as absence; root open, metadata, enumeration and read errors remain genuine I/O.
No live share is contacted by the Windows raw-code test.

```rust
#[test]
fn reader_enumeration_failure_is_not_absence() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().canonicalize().unwrap().join("plain-file");
    fs::write(&path, b"payload").unwrap();
    let reader = Reader::open(&path).unwrap();
    let error = reader.names().unwrap_err();
    assert!(!super::is_missing(&error));
    assert!(!is_unsafe(&error));
    assert!(!super::is_missing(&std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "metadata or read failure"
    )));
}

#[cfg(windows)]
#[test]
fn reader_windows_missing_lookup_errors_are_specific() {
    for code in [2, 3] {
        let error = super::mark_missing_lookup(std::io::Error::from_raw_os_error(code));
        assert!(super::is_missing(&error));
    }
    for code in [15, 53, 67] {
        let error = super::mark_missing_lookup(std::io::Error::from_raw_os_error(code));
        assert!(!super::is_missing(&error));
        assert_eq!(error.raw_os_error(), Some(code));
    }
}

#[cfg(windows)]
#[test]
fn reader_windows_inventory_continues_after_reparse() {
    use crate::cli::AgentTarget;
    use crate::commands::skills::InstallScope;
    use crate::output::resources::skills::InstallationStatus::{Foreign, Missing};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    fs::create_dir(root.join("outside")).unwrap();
    fs::create_dir(root.join(".agents")).unwrap();
    fs::write(root.join("outside/marker"), b"keep").unwrap();
    set_junction(&root.join("outside"), &root.join(".agents"));
    let records = crate::skills::inventory::inventory_for(
        AgentTarget::All,
        &InstallScope::Project(root.clone()),
        None,
    )
    .unwrap();
    assert!(records
        .iter()
        .all(|record| record.installations[0].status == Foreign
            && record.installations[1].status == Missing));
    assert_eq!(fs::read(root.join("outside/marker")).unwrap(), b"keep");
    assert!(!root.join(".claude").exists());
}

#[cfg(windows)]
fn managed_windows_reference(root: &std::path::Path) -> std::path::PathBuf {
    for layout in [".agents", ".claude"] {
        let target = root.join(layout).join("skills/bzr-reference");
        fs::create_dir_all(&target).unwrap();
        for file in crate::skills::embedded::files() {
            let Some(relative) = file.relative_path.strip_prefix("bzr-reference/") else {
                continue;
            };
            let path = target.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, file.bytes).unwrap();
        }
        fs::write(target.join(crate::skills::installer::SENTINEL),
            b"managed-by: bzr-skill\ninstalled-skill: bzr-reference\nsource-version: old\nsource-commit: old\n"
        ).unwrap();
    }
    root.join(".agents/skills/bzr-reference")
}

#[cfg(windows)]
fn windows_reference_statuses(
    root: &std::path::Path,
) -> Vec<crate::output::resources::skills::InstallationStatus> {
    let records = crate::skills::inventory::inventory_for(
        crate::cli::AgentTarget::All,
        &crate::commands::skills::InstallScope::Project(root.to_path_buf()),
        None,
    )
    .unwrap();
    let record = records
        .iter()
        .find(|record| record.name == "bzr-reference")
        .unwrap();
    record
        .installations
        .iter()
        .map(|installation| installation.status)
        .collect()
}

#[cfg(windows)]
#[test]
fn reader_windows_managed_reparse_is_foreign() {
    use crate::output::resources::skills::InstallationStatus::{Foreign, Installed};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let target = managed_windows_reference(&root);
    assert_eq!(windows_reference_statuses(&root), [Installed, Installed]);
    let outside = root.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("marker"), b"keep").unwrap();
    let payload = target.join("reference");
    let original = root.join("original-reference");
    fs::rename(&payload, &original).unwrap();
    fs::create_dir(&payload).unwrap();
    set_junction(&outside, &payload);
    assert_eq!(windows_reference_statuses(&root), [Foreign, Installed]);
    assert_eq!(fs::read(outside.join("marker")).unwrap(), b"keep");
    fs::remove_dir(&payload).unwrap();
    fs::rename(&original, &payload).unwrap();
    let sentinel = target.join(crate::skills::installer::SENTINEL);
    fs::remove_file(&sentinel).unwrap();
    fs::create_dir(&sentinel).unwrap();
    set_junction(&outside, &sentinel);
    assert_eq!(windows_reference_statuses(&root), [Foreign, Installed]);
    assert_eq!(fs::read(outside.join("marker")).unwrap(), b"keep");
}
```

Append to inventory_tests.rs:

```rust
#[test]
fn installed_inventory_enumeration_error_has_path_context() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().canonicalize().unwrap().join("plain-file");
    fs::write(&path, b"payload").unwrap();
    let reader = super::super::reader::Reader::open(&path).unwrap();
    let error = super::compare(reader, &path, INSPECTED).unwrap_err();
    assert_eq!(error.error_type(), "io");
    let error = error.to_string();
    assert!(error.contains("enumerate installed skill"), "{error}");
    assert!(error.contains("plain-file"), "{error}");
}
```

Verification: Mode focused-test; make test-one T=reader and make test-one
T=installed_inventory. The raw-code test is also required in native Windows CI.
Deliberately classify raw53 as missing and observe the specific Windows classifier
case fail in the native gate. Temporarily replace names() error propagation with an
empty successful list and observe the enumeration-error tests fail, then restore.
Existing inventory integration case is mandatory: change its five-field assertion
to six, assert record["installations"] == serde_json::json!([]), and otherwise leave
its isolation, LLVM_PROFILE_FILE forwarding and strict directory proof intact.
