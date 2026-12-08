#![expect(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use clap::Command;

use super::generate;
use crate::manifest::{sha256_hex, Manifest, MANIFEST_NAME};

fn tree_a() -> Command {
    Command::new("bzr")
        .about("root")
        .subcommand(Command::new("alpha").about("alpha, first wording"))
        .subcommand(Command::new("beta").about("beta"))
}

/// Tree A with `beta` removed, `gamma` added and `alpha` reworded.
fn tree_b() -> Command {
    Command::new("bzr")
        .about("root")
        .subcommand(Command::new("alpha").about("alpha, second wording"))
        .subcommand(Command::new("gamma").about("gamma"))
}

/// Pages rendered by `clap_mangen` directly, with no reconciliation.
fn render(cmd: Command) -> BTreeMap<String, Vec<u8>> {
    let dir = tempfile::tempdir().unwrap();
    clap_mangen::generate_to(cmd, dir.path()).unwrap();
    fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            (name, fs::read(entry.path()).unwrap())
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
enum Entry {
    File(Vec<u8>),
    Link(PathBuf),
    Dir,
}

/// Every top-level entry of `dir`, without following links.
fn snapshot(dir: &Path) -> BTreeMap<String, Entry> {
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let path = entry.path();
            let kind = entry.file_type().unwrap();
            let state = if kind.is_symlink() {
                Entry::Link(fs::read_link(&path).unwrap())
            } else if kind.is_dir() {
                Entry::Dir
            } else {
                Entry::File(fs::read(&path).unwrap())
            };
            (entry.file_name().into_string().unwrap(), state)
        })
        .collect()
}

fn manifest_of(dir: &Path) -> Manifest {
    Manifest::parse(&fs::read(dir.join(MANIFEST_NAME)).unwrap()).unwrap()
}

fn expected_manifest(pages: &BTreeMap<String, Vec<u8>>) -> Manifest {
    Manifest {
        entries: pages
            .iter()
            .map(|(name, bytes)| (name.clone(), sha256_hex(bytes)))
            .collect(),
    }
}

/// Runs `cmd` expecting a refusal that names every needle and changes nothing.
fn expect_refusal(dir: &Path, cmd: Command, needles: &[&str]) {
    let before = snapshot(dir);
    let err = format!("{:#}", generate(cmd, dir).unwrap_err());
    for needle in needles {
        assert!(err.contains(needle), "expected {needle:?} in: {err}");
    }
    assert_eq!(snapshot(dir), before, "a refused run must change nothing");
}

fn kept_names(summary: &super::Summary) -> Vec<&str> {
    summary.kept.iter().map(|(name, _)| name.as_str()).collect()
}

#[test]
fn regenerating_removes_owned_stale_pages_and_keeps_unrelated_files() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    let first = generate(tree_a(), out).unwrap();
    assert_eq!((first.written, first.unchanged, first.removed), (3, 0, 0));
    fs::write(out.join("notes.txt"), "mine").unwrap();
    fs::write(out.join("bzr-user.1"), "user page").unwrap();

    let second = generate(tree_b(), out).unwrap();

    let pages = render(tree_b());
    assert_eq!((second.written, second.removed), (3, 1));
    assert!(second.kept.is_empty());
    let mut expected: BTreeMap<String, Entry> = pages
        .iter()
        .map(|(name, bytes)| (name.clone(), Entry::File(bytes.clone())))
        .collect();
    expected.insert("notes.txt".into(), Entry::File(b"mine".to_vec()));
    expected.insert("bzr-user.1".into(), Entry::File(b"user page".to_vec()));
    let mut actual = snapshot(out);
    assert!(actual.remove(MANIFEST_NAME).is_some());
    assert_eq!(actual, expected);
    assert_eq!(manifest_of(out), expected_manifest(&pages));
}

#[test]
fn unchanged_tree_rewrites_no_page() {
    let dir = tempfile::tempdir().unwrap();
    generate(tree_a(), dir.path()).unwrap();
    let again = generate(tree_a(), dir.path()).unwrap();
    assert_eq!((again.written, again.unchanged, again.removed), (0, 3, 0));
    assert_eq!(
        manifest_of(dir.path()),
        expected_manifest(&render(tree_a()))
    );
}

#[test]
fn edited_stale_page_survives_and_is_no_longer_tracked() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    generate(tree_a(), out).unwrap();
    fs::write(out.join("bzr-beta.1"), "edited").unwrap();

    let summary = generate(tree_b(), out).unwrap();

    assert_eq!(kept_names(&summary), ["bzr-beta.1"]);
    assert_eq!(summary.removed, 0);
    assert_eq!(fs::read(out.join("bzr-beta.1")).unwrap(), b"edited");
    assert!(!manifest_of(out).entries.contains_key("bzr-beta.1"));
    let again = generate(tree_b(), out).unwrap();
    assert!(
        again.kept.is_empty(),
        "unrecorded files are never inspected"
    );
    assert_eq!(fs::read(out.join("bzr-beta.1")).unwrap(), b"edited");
}

#[test]
fn nonregular_stale_path_survives() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    generate(tree_a(), out).unwrap();
    fs::remove_file(out.join("bzr-beta.1")).unwrap();
    fs::create_dir(out.join("bzr-beta.1")).unwrap();

    let summary = generate(tree_b(), out).unwrap();

    assert_eq!(kept_names(&summary), ["bzr-beta.1"]);
    assert!(out.join("bzr-beta.1").is_dir());
}

#[test]
fn unrecorded_identical_pages_are_collisions() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in render(tree_a()) {
        fs::write(dir.path().join(name), bytes).unwrap();
    }
    expect_refusal(
        dir.path(),
        tree_a(),
        &[
            "bzr.1",
            "bzr-alpha.1",
            "bzr-beta.1",
            "not recorded",
            "nothing was changed",
        ],
    );
}

#[test]
fn edited_or_nonregular_active_destinations_are_collisions() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    generate(tree_a(), out).unwrap();
    fs::write(out.join("bzr-alpha.1"), "edited").unwrap();
    fs::create_dir(out.join("bzr-gamma.1")).unwrap();
    expect_refusal(
        out,
        tree_b(),
        &["bzr-alpha.1: modified", "bzr-gamma.1: not a regular file"],
    );
}

#[test]
fn invalid_manifests_halt_before_any_change() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    generate(tree_a(), out).unwrap();
    let manifest = out.join(MANIFEST_NAME);

    fs::write(&manifest, "BZR-MANPAGES 2\n").unwrap();
    expect_refusal(out, tree_b(), &[MANIFEST_NAME, "invalid"]);

    let hash = "0".repeat(64);
    fs::write(&manifest, format!("BZR-MANPAGES 1\n{hash}\t../bzr.1\n")).unwrap();
    expect_refusal(out, tree_b(), &[MANIFEST_NAME, "invalid"]);

    fs::remove_file(&manifest).unwrap();
    fs::create_dir(&manifest).unwrap();
    expect_refusal(out, tree_b(), &[MANIFEST_NAME, "not a regular file"]);
}

#[test]
fn replacing_a_page_leaves_hardlink_siblings_intact() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    generate(tree_a(), out).unwrap();
    fs::hard_link(out.join("bzr-alpha.1"), out.join("sibling")).unwrap();

    generate(tree_b(), out).unwrap();

    assert_eq!(
        fs::read(out.join("sibling")).unwrap(),
        render(tree_a())["bzr-alpha.1"]
    );
    assert_eq!(
        fs::read(out.join("bzr-alpha.1")).unwrap(),
        render(tree_b())["bzr-alpha.1"]
    );
}

#[test]
fn retry_after_stale_page_already_removed_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    generate(tree_a(), out).unwrap();
    fs::remove_file(out.join("bzr-beta.1")).unwrap();

    let summary = generate(tree_b(), out).unwrap();

    assert!(summary.kept.is_empty());
    assert_eq!(manifest_of(out), expected_manifest(&render(tree_b())));
}

#[test]
fn retry_after_active_page_already_installed_is_a_collision() {
    let new_pages = render(tree_b());
    for (name, reason) in [("bzr-alpha.1", "modified"), ("bzr-gamma.1", "not recorded")] {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path();
        generate(tree_a(), out).unwrap();
        fs::write(out.join(name), &new_pages[name]).unwrap();
        expect_refusal(out, tree_b(), &[&format!("{name}: {reason}")]);
    }
}

#[test]
fn retry_after_first_run_without_manifest_is_a_collision() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    generate(tree_a(), out).unwrap();
    fs::remove_file(out.join(MANIFEST_NAME)).unwrap();
    expect_refusal(out, tree_a(), &["bzr-alpha.1: not recorded"]);
}

#[test]
fn staged_page_with_invalid_name_halts_before_any_change() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    generate(tree_a(), out).unwrap();
    let bad = tree_a().subcommand(Command::new("Bad_Name"));
    expect_refusal(out, bad, &["bzr-Bad_Name.1", "not a valid page name"]);
}

fn is_case_insensitive(dir: &Path) -> bool {
    fs::write(dir.join("probe"), "").unwrap();
    let insensitive = fs::symlink_metadata(dir.join("PROBE")).is_ok();
    fs::remove_file(dir.join("probe")).unwrap();
    insensitive
}

#[test]
fn case_only_renamed_stale_page_is_never_removed() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    generate(tree_a(), out).unwrap();
    fs::rename(out.join("bzr-beta.1"), out.join("BZR-BETA.1")).unwrap();
    let bytes = fs::read(out.join("BZR-BETA.1")).unwrap();

    let summary = generate(tree_b(), out).unwrap();

    if is_case_insensitive(out) {
        assert_eq!(kept_names(&summary), ["bzr-beta.1"]);
    } else {
        assert!(summary.kept.is_empty(), "absent on a case-sensitive volume");
    }
    assert_eq!(fs::read(out.join("BZR-BETA.1")).unwrap(), bytes);
}

#[test]
fn case_only_renamed_active_page_is_an_alias_or_unrelated() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    generate(tree_a(), out).unwrap();
    fs::rename(out.join("bzr-alpha.1"), out.join("BZR-ALPHA.1")).unwrap();

    if is_case_insensitive(out) {
        expect_refusal(out, tree_b(), &["bzr-alpha.1: alias"]);
    } else {
        let before = fs::read(out.join("BZR-ALPHA.1")).unwrap();
        generate(tree_b(), out).unwrap();
        assert_eq!(fs::read(out.join("BZR-ALPHA.1")).unwrap(), before);
        assert!(out.join("bzr-alpha.1").is_file());
    }
}

#[test]
fn case_only_renamed_manifest_is_an_alias_or_absent() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path();
    generate(tree_a(), out).unwrap();
    fs::rename(
        out.join(MANIFEST_NAME),
        out.join(MANIFEST_NAME.to_uppercase()),
    )
    .unwrap();

    if is_case_insensitive(out) {
        expect_refusal(out, tree_a(), &[MANIFEST_NAME, "alias"]);
    } else {
        expect_refusal(out, tree_a(), &["bzr-alpha.1: not recorded"]);
    }
}

#[cfg(unix)]
mod unix {
    use std::fs;
    use std::os::unix::fs::{symlink, PermissionsExt};

    use super::{expect_refusal, generate, kept_names, render, snapshot, tree_a, tree_b, Entry};
    use crate::manifest::MANIFEST_NAME;

    #[test]
    fn symlinked_active_page_is_a_collision() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let out = dir.path();
        generate(tree_a(), out).unwrap();
        let target = elsewhere.path().join("alpha");
        fs::rename(out.join("bzr-alpha.1"), &target).unwrap();
        symlink(&target, out.join("bzr-alpha.1")).unwrap();
        expect_refusal(out, tree_b(), &["bzr-alpha.1: not a regular file"]);
        assert_eq!(fs::read(&target).unwrap(), render(tree_a())["bzr-alpha.1"]);
    }

    #[test]
    fn symlinked_stale_page_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let out = dir.path();
        generate(tree_a(), out).unwrap();
        let target = elsewhere.path().join("beta");
        fs::rename(out.join("bzr-beta.1"), &target).unwrap();
        symlink(&target, out.join("bzr-beta.1")).unwrap();

        let summary = generate(tree_b(), out).unwrap();

        assert_eq!(kept_names(&summary), ["bzr-beta.1"]);
        assert_eq!(snapshot(out)["bzr-beta.1"], Entry::Link(target.clone()));
        assert_eq!(fs::read(&target).unwrap(), render(tree_a())["bzr-beta.1"]);
    }

    #[test]
    fn symlinked_manifest_halts() {
        let dir = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let out = dir.path();
        generate(tree_a(), out).unwrap();
        let target = elsewhere.path().join("manifest");
        fs::rename(out.join(MANIFEST_NAME), &target).unwrap();
        symlink(&target, out.join(MANIFEST_NAME)).unwrap();
        expect_refusal(out, tree_a(), &[MANIFEST_NAME, "not a regular file"]);
    }

    /// Makes `path` unreadable; false when the process can read it anyway (root).
    fn make_unreadable(path: &std::path::Path) -> bool {
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).unwrap();
        fs::read(path).is_err()
    }

    #[test]
    fn unreadable_manifest_or_page_halts() {
        for name in [MANIFEST_NAME, "bzr-alpha.1"] {
            let dir = tempfile::tempdir().unwrap();
            let out = dir.path();
            generate(tree_a(), out).unwrap();
            let path = out.join(name);
            if make_unreadable(&path) {
                let err = format!("{:#}", generate(tree_b(), out).unwrap_err());
                assert!(err.contains(name), "expected {name} in: {err}");
                fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
                assert_eq!(
                    fs::read(out.join("bzr-beta.1")).unwrap(),
                    render(tree_a())["bzr-beta.1"]
                );
            }
        }
    }
}
