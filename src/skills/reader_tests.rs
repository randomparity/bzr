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
    // Unix socket address limits must not depend on the caller's TMPDIR length.
    let temp = tempfile::tempdir_in("/tmp").unwrap();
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
fn reader_windows_parent_selectors_match_direct_inventory() {
    use crate::output::resources::skills::InstallationStatus::Installed;
    let temp = tempfile::tempdir().unwrap();
    let canonical = temp.path().canonicalize().unwrap();
    let printed = canonical.to_str().unwrap();
    let root = std::path::PathBuf::from(printed.strip_prefix(r"\\?\").unwrap());
    managed_windows_reference(&root);
    fs::create_dir(root.join("nested")).unwrap();
    let direct = windows_reference_statuses(&root);
    assert_eq!(direct, [Installed, Installed]);
    assert_eq!(windows_reference_statuses(&root.join(r"nested\..")), direct);
    assert_eq!(windows_reference_statuses(&root.join(r"absent\..")), direct);
    assert!(!root.join("absent").exists());
    assert_eq!(windows_reference_statuses(&canonical), direct);
    let volume = root.ancestors().last().unwrap();
    assert!(Reader::open(volume).unwrap().metadata().unwrap().is_dir());
}

#[cfg(windows)]
#[test]
fn reader_windows_linked_root_matches_direct_inventory() {
    use crate::output::resources::skills::InstallationStatus::Installed;
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let (root, link) = (base.join("root"), base.join("link"));
    managed_windows_reference(&root);
    fs::create_dir(&link).unwrap();
    set_junction(&root, &link);
    assert_eq!(windows_reference_statuses(&link), [Installed, Installed]);
    assert_eq!(
        windows_reference_statuses(&link),
        windows_reference_statuses(&root)
    );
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
