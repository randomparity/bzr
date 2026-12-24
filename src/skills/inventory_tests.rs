#![expect(clippy::unwrap_used)]

use super::{embedded, inventory, records_from_payload, EmbeddedFile};

const ENTRY: &[u8] = b"---\ndescription: Example\n---\n";

#[test]
fn installed_inventory_rejects_non_unicode_roots_before_inspection() {
    use crate::cli::AgentTarget;
    use crate::commands::skills::InstallScope;
    #[cfg(unix)]
    let leaf = {
        use std::os::unix::ffi::OsStringExt as _;
        std::ffi::OsString::from_vec(vec![b'r', 0xff])
    };
    #[cfg(windows)]
    let leaf = {
        use std::os::windows::ffi::OsStringExt as _;
        std::ffi::OsString::from_wide(&[114, 0xd800])
    };
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap().join(leaf);
    for scope in [InstallScope::Project(root.clone()), InstallScope::Global] {
        let error = super::inventory_for(AgentTarget::All, &scope, Some(&root)).unwrap_err();
        assert_eq!(error.exit_code(), 7);
        let message = error.to_string();
        assert!(message.contains("skill-list inspection"));
        assert!(message.contains("Unicode"));
        assert!(message.contains("use a Unicode home or project path"));
        assert!(!root.exists());
    }
}

#[test]
fn bundled_inventory_hash_matches_independent_framed_vector() {
    let records = records_from_payload(&[
        EmbeddedFile {
            relative_path: "bzr-z/é.txt",
            bytes: b"\x00data\xff",
        },
        EmbeddedFile {
            relative_path: "bzr-z/SKILL.md",
            bytes: ENTRY,
        },
    ])
    .unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].name, "bzr-z");
    assert_eq!(records[0].description, "Example");
    // Python hashlib + struct.pack('>Q', byte length), independently calculated.
    assert_eq!(
        records[0].sha256,
        "0577602c8e989386f5c29d1b674233c4923677277fc49b76730dd4680a0aaadb"
    );
}

#[test]
fn bundled_inventory_sorts_names_and_ignores_file_input_order() {
    let mut files = [
        EmbeddedFile {
            relative_path: "bzr-a-b/SKILL.md",
            bytes: ENTRY,
        },
        EmbeddedFile {
            relative_path: "bzr-a/SKILL.md",
            bytes: ENTRY,
        },
    ];
    let records = records_from_payload(&files).unwrap();
    assert_eq!(
        records.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["bzr-a", "bzr-a-b"]
    );
    files.reverse();
    assert_eq!(records_from_payload(&files).unwrap(), records);
}

#[test]
fn bundled_inventory_hash_separates_paths_content_and_boundaries() {
    let hash = |path, bytes| {
        records_from_payload(&[
            EmbeddedFile {
                relative_path: "bzr-z/SKILL.md",
                bytes: ENTRY,
            },
            EmbeddedFile {
                relative_path: path,
                bytes,
            },
        ])
        .unwrap()
        .remove(0)
        .sha256
    };
    assert_ne!(hash("bzr-z/a", b"bc"), hash("bzr-z/ab", b"c"));
    assert_ne!(hash("bzr-z/a", b"bc"), hash("bzr-z/a", b"bd"));
    assert_ne!(hash("bzr-z/a", b"bc"), hash("bzr-z/b", b"bc"));
    let record = records_from_payload(&[EmbeddedFile {
        relative_path: "bzr-z/SKILL.md",
        bytes: ENTRY,
    }])
    .unwrap()
    .remove(0);
    assert_eq!(
        record.sha256,
        "b4cd81471ce50299c0e3146355045d53d671c431fe0c1e96c7bcdf52e09fc7f3"
    );
}

#[test]
fn bundled_inventory_rejects_malformed_metadata_with_skill_and_remedy() {
    let invalid: &[&[u8]] = &[
        b"\xff",
        b"description: x\n---\n",
        b"---\ndescription: x\n",
        b"---\nname: bzr-z\n---\n",
        b"---\ndescription : Not canonical\n---\n",
        b"---\ndescription: \n---\n",
        b"---\ndescription:  \t\n---\n",
        b"---\ndescription: x\ndescription: y\n---\n",
        b"---\ndescription: Example\ndescription:\n---\n",
        b"---\ndescription:\ndescription: Example\n---\n",
        b"---\ndescription: Example\ndescription:missing-space\n---\n",
        b"---\ndescription: Example\ndescription:\tmissing-space\n---\n",
    ];
    for bytes in invalid {
        let error = records_from_payload(&[EmbeddedFile {
            relative_path: "bzr-z/SKILL.md",
            bytes,
        }])
        .unwrap_err()
        .to_string();
        assert!(error.contains("bzr-z"), "{error}");
        assert!(error.contains("rebuild"), "{error}");
    }
    let error = records_from_payload(&[EmbeddedFile {
        relative_path: "bzr-z/reference/file",
        bytes: b"data",
    }])
    .unwrap_err()
    .to_string();
    assert!(error.contains("bzr-z") && error.contains("SKILL.md") && error.contains("rebuild"));
}

#[test]
fn bundled_inventory_matches_compiled_names_and_provenance() {
    let records = inventory().unwrap();
    let mut names = embedded::skill_names();
    names.sort_unstable();
    assert_eq!(
        records.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        names
    );
    for record in records {
        assert!(!record.description.trim().is_empty());
        assert_eq!(record.source_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(record.source_commit, env!("BZR_GIT_SHA"));
        assert_eq!(record.sha256.len(), 64);
    }
}

#[test]
fn bundled_inventory_preserves_inline_separators_and_canonical_keys() {
    let cases: &[(&[u8], &str)] = &[
        (
            b"---\ndescription: Read --- as a separator\n---\n",
            "Read --- as a separator",
        ),
        (
            b"---\ndescription : Outside\ndescription: Canonical\n---\n",
            "Canonical",
        ),
        (
            b"---\ndescription: Canonical\ndescription : Outside\n---\n",
            "Canonical",
        ),
    ];
    for (bytes, expected) in cases {
        let record = records_from_payload(&[EmbeddedFile {
            relative_path: "bzr-z/SKILL.md",
            bytes,
        }])
        .unwrap()
        .remove(0);
        assert_eq!(record.description, *expected);
    }
}

use crate::output::resources::skills::InstallationStatus::{Foreign, Installed, Missing, Outdated};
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
    let read_denied = fs::File::open(&payload).is_err();
    let result = super::inspect(&target, "bzr-example", INSPECTED);
    fs::set_permissions(&payload, fs::Permissions::from_mode(0o600)).unwrap();
    if read_denied {
        let error = result.unwrap_err().to_string();
        assert!(
            error.contains("open installed payload") && error.contains("reference/data"),
            "{error}"
        );
    } else {
        assert_eq!(result.unwrap(), Outdated);
    }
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

#[cfg(unix)]
#[test]
fn installed_inventory_finds_installation_below_linked_roots() {
    use crate::cli::AgentTarget::Claude;
    use crate::commands::skills::InstallScope::{Global, Project};
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("parent/root");
    fs::create_dir_all(&root).unwrap();
    super::super::installer::install(super::super::installer::InstallRequest {
        agent: Claude,
        scope: Project(root.clone()),
        home: None,
    })
    .unwrap();
    let (link, below_link) = (base.join("link"), base.join("parent-link/root"));
    symlink(&root, &link).unwrap();
    symlink(base.join("parent"), base.join("parent-link")).unwrap();
    for (scope, home, selected) in [
        (Project(link.clone()), None, &link),
        (Project(below_link.clone()), None, &below_link),
        (Global, Some(link.as_path()), &link),
    ] {
        for record in super::inventory_for(Claude, &scope, home).unwrap() {
            let installation = &record.installations[0];
            assert_eq!(installation.status, Installed, "{}", installation.path);
            let expected = selected.join(".claude/skills").join(&record.name);
            assert_eq!(installation.path, expected.display().to_string());
        }
    }
}

#[cfg(unix)]
#[test]
fn installed_inventory_link_below_root_and_unresolvable_roots_keep_status() {
    use crate::cli::AgentTarget::Claude;
    use crate::commands::skills::InstallScope::Project;
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("root");
    fs::create_dir(&root).unwrap();
    super::super::installer::install(super::super::installer::InstallRequest {
        agent: Claude,
        scope: Project(root.clone()),
        home: None,
    })
    .unwrap();
    fs::rename(root.join(".claude"), base.join("moved")).unwrap();
    symlink(base.join("moved"), root.join(".claude")).unwrap();
    symlink(&root, base.join("link")).unwrap();
    symlink(base.join("nowhere"), base.join("dangling")).unwrap();
    symlink(base.join("loop"), base.join("loop")).unwrap();
    for (selected, status) in [
        ("root", Foreign),
        ("link", Foreign),
        ("absent", Missing),
        ("link/absent", Foreign),
        ("dangling", Foreign),
        ("loop", Foreign),
    ] {
        let records = super::inventory_for(Claude, &Project(base.join(selected)), None).unwrap();
        assert!(
            records.iter().all(|r| r.installations[0].status == status),
            "{selected}"
        );
    }
}
