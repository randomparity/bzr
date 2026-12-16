use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use super::{checkout_dirs, checkout_sha, git_rerun_paths, validate_skill_name};

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new(label: &str) -> Self {
        let sequence = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "bzr-build-tests-{}-{label}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&path).expect("create build-script test fixture");
        Self(fs::canonicalize(path).expect("canonicalize build-script test fixture"))
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove build-script test fixture");
    }
}

#[test]
fn excludes_python_caches_at_any_depth_from_skill_payloads() {
    let fixture = Fixture::new("python-caches");
    let root = fixture.path();
    let expected = [
        "example/SKILL.md",
        "example/__pycache__-old/file",
        "example/data.pyc/file",
        "example/scripts/tests/sample",
        "example/scripts/x.py",
        "example/scripts/x.pyc.txt",
    ];
    let excluded = [
        "example/__pycache__/x.pyc",
        "example/scripts/__pycache__/nested/data",
        "example/scripts/x.pyc",
        "example/.pyc",
        "example/tests/fixture",
    ];
    for name in expected.into_iter().chain(excluded) {
        let path = root.join(name);
        fs::create_dir_all(path.parent().expect("fixture parent")).expect("create directory");
        fs::write(path, []).expect("write fixture file");
    }

    let files = super::collect_payload_files(root).expect("collect skill payload");
    let paths: Vec<_> = files
        .iter()
        .map(|file| file.relative_path.as_str())
        .collect();
    assert_eq!(paths, expected);
}

#[test]
fn accepts_canonical_skill_names() {
    for name in ["bzr-setup", "bzr-file-bug", "skill1", "a1-b2-c3"] {
        assert!(validate_skill_name(name).is_ok(), "{name}");
    }
}

#[test]
fn rejects_non_ascii_and_control_characters() {
    for name in ["bzr-café", "bzr-file\nbug", "bzr-file\rbug"] {
        assert!(validate_skill_name(name).is_err(), "{name:?}");
    }
}

#[test]
fn rejects_empty_and_malformed_hyphen_separators() {
    for name in ["", "-bzr", "bzr-", "bzr--file", "Bzr-file", "bzr_file"] {
        assert!(validate_skill_name(name).is_err(), "{name:?}");
    }
}

#[test]
fn watches_head_and_symbolic_branch_ref_in_a_normal_checkout() {
    let fixture = Fixture::new("normal-git-dir");
    let git_dir = fixture.path().join(".git");
    fs::create_dir_all(git_dir.join("refs/heads")).expect("create refs directory");
    fs::write(git_dir.join("HEAD"), "ref: refs/heads/topic\n").expect("write HEAD");

    assert_eq!(
        git_rerun_paths(&git_dir, &git_dir),
        vec![
            git_dir.join("HEAD"),
            git_dir.clone(),
            git_dir.join("refs/heads/topic")
        ]
    );
}

#[test]
fn watches_head_and_its_directory_in_a_detached_checkout() {
    let fixture = Fixture::new("detached");
    let git_dir = fixture.path().join(".git");
    fs::create_dir(&git_dir).expect("create git directory");
    fs::write(git_dir.join("HEAD"), "0123456789abcdef\n").expect("write HEAD");

    assert_eq!(
        git_rerun_paths(&git_dir, &git_dir),
        vec![git_dir.join("HEAD"), git_dir.clone()]
    );
}

#[test]
fn resolves_worktree_head_and_shared_symbolic_ref() {
    let fixture = Fixture::new("worktree");
    let checkout = fixture.path().join("checkout");
    git(fixture.path(), &["init", "-q"]);
    commit(fixture.path(), "initial commit");
    git(
        fixture.path(),
        &[
            "worktree",
            "add",
            "-b",
            "topic",
            checkout.to_str().expect("UTF-8 fixture path"),
        ],
    );
    let (git_dir, common_dir) = checkout_dirs(&checkout).expect("resolve linked worktree");
    assert_eq!(
        git_rerun_paths(&git_dir, &common_dir)
            .iter()
            .map(|p| fs::canonicalize(p).expect("canonicalize watch file"))
            .collect::<Vec<_>>(),
        vec![
            fixture.path().join(".git/worktrees/checkout/HEAD"),
            fixture.path().join(".git/worktrees/checkout"),
            fixture.path().join(".git/refs/heads/topic")
        ]
    );
}

#[test]
fn package_tree_without_git_metadata_has_no_git_watch_paths() {
    let fixture = Fixture::new("package");

    assert!(checkout_sha(fixture.path()).is_none());
}

fn command(dir: &Path, program: &str) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    cmd.current_dir(dir);
    for (name, _) in std::env::vars_os() {
        if name
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            cmd.env_remove(name);
        }
    }
    cmd.env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join("empty.gitconfig"));
    cmd
}

fn stdout(cmd: &mut std::process::Command) -> String {
    let output = cmd.output().expect("launch fixture command");
    assert!(
        output.status.success(),
        "{cmd:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("fixture command UTF-8 output")
}

fn git(dir: &Path, args: &[&str]) -> String {
    stdout(command(dir, "git").args(args)).trim_end().to_owned()
}

fn commit(dir: &Path, message: &str) -> String {
    git(
        dir,
        &[
            "-c",
            "user.name=fixture",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--allow-empty",
            "-m",
            message,
        ],
    );
    git(dir, &["rev-parse", "--short=8", "HEAD"])
}

fn package(dir: &Path) {
    fs::create_dir_all(dir.join("src")).expect("create fixture sources");
    fs::create_dir_all(dir.join("content/skills/example")).expect("create fixture skill directory");
    fs::write(dir.join("content/skills/example/SKILL.md"), "fixture").expect("write fixture skill");
    fs::write(dir.join("build.rs"), include_bytes!("build.rs"))
        .expect("copy production build script");
    fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname='sha-probe'\nversion='0.1.0'\nedition='2021'\n",
    )
    .expect("write fixture Cargo manifest");
    fs::write(
        dir.join("src/main.rs"),
        r#"fn main() { println!("{}", env!("BZR_GIT_SHA")); }"#,
    )
    .expect("write fixture entry point");
}

fn assert_build(dir: &Path, target: &Path, vars: &[(&str, &Path)], sha: &str, fresh: bool) {
    let mut cargo = command(dir, "cargo");
    // Launch from the project so rustup selects its pinned toolchain.
    cargo
        .current_dir(std::env::current_dir().expect("get project directory"))
        .args([
            "run",
            "--message-format=json",
            "--offline",
            "--manifest-path",
        ])
        .arg(dir.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(target);
    for &(key, value) in vars {
        cargo.env(key, value);
    }
    let messages = stdout(&mut cargo);
    let binary = messages
        .lines()
        .find(|line| line.contains("\"kind\":[\"bin\"]"))
        .expect("Cargo emitted a binary artifact");
    assert_eq!(messages.lines().last(), Some(sha), "{vars:?}");
    assert_eq!(binary.contains("\"fresh\":true"), fresh, "{binary}");
}

#[test]
fn cargo_uses_the_source_checkout_across_routing_changes() {
    let fixture = Fixture::new("checkout-identity");
    let root = fixture.path();
    let source = root.join("source");
    let foreign = root.join("foreign");
    let warm = root.join("warm");
    package(&source);
    fs::create_dir(&foreign).expect("create foreign repository");
    git(&source, &["init", "-q"]);
    git(&foreign, &["init", "-q"]);
    let source_sha = commit(&source, "source");
    assert_ne!(source_sha, commit(&foreign, "foreign"));
    let foreign_git = foreign.join(".git");
    let route = [("GIT_DIR", foreign_git.as_path())];
    assert_build(&source, &warm, &[], &source_sha, false);
    assert_build(&source, &warm, &route, &source_sha, true);
    assert_build(&source, &root.join("clean"), &route, &source_sha, false);
    commit(&foreign, "foreign advances");
    assert_build(&source, &warm, &route, &source_sha, true);
    let updated = commit(&source, "source advances");
    assert_build(&source, &warm, &route, &updated, false);
    assert_build(
        &source,
        &root.join("clean-updated"),
        &route,
        &updated,
        false,
    );

    let absent = root.join("missing");
    for key in ["GIT_COMMON_DIR", "GIT_OBJECT_DIRECTORY", "GIT_WORK_TREE"] {
        assert_build(&source, &root.join(key), &[(key, &absent)], &updated, false);
    }
    let backend = [("GIT_REFERENCE_BACKEND", Path::new("reftable"))];
    assert_build(&source, &warm, &backend, &updated, true);
    assert_build(
        &source,
        &root.join("ref-backend"),
        &backend,
        &updated,
        false,
    );

    let linked = root.join("linked");
    git(
        &source,
        &[
            "worktree",
            "add",
            "--detach",
            linked.to_str().expect("UTF-8 fixture path"),
            "HEAD",
        ],
    );
    package(&linked);
    assert_build(
        &linked,
        &root.join("linked-target"),
        &route,
        &updated,
        false,
    );

    let linked_sha = commit(&linked, "distinct linked HEAD");
    assert_ne!(linked_sha, updated);
    assert_build(
        &linked,
        &root.join("linked-target"),
        &route,
        &linked_sha,
        false,
    );

    let export = foreign.join("export");
    package(&export);
    let exported = root.join("exported-target");
    assert_build(&export, &exported, &route, "unknown", false);
    assert_build(&export, &exported, &[], "unknown", true);
    fs::create_dir(export.join(".git")).expect("create invalid nested Git directory");
    assert_build(&export, &root.join("invalid"), &[], "unknown", false);
}

#[cfg(unix)]
#[test]
fn entry_inspection_errors_do_not_identify_an_export() {
    let fixture = Fixture::new("git-entry-error");
    let file = fixture.path().join("file");
    fs::write(&file, []).expect("create non-directory fixture");
    assert!(!super::checkout_entry_absent(&file));
}

#[cfg(unix)]
#[test]
fn cargo_recovers_after_access_to_a_symlinked_git_directory_returns() {
    use std::os::unix::fs::{symlink, PermissionsExt};

    let fixture = Fixture::new("git-access");
    let root = fixture.path();
    let checkout = root.join("source");
    package(&checkout);
    git(&checkout, &["init", "-q"]);
    let sha = commit(&checkout, "source");
    let link = checkout.join(".git");
    let parent = root.join("private");
    let admin = parent.join("admin");
    let hidden = root.join("hidden");
    fs::create_dir(&parent).expect("create Git directory parent");
    fs::rename(&link, &admin).expect("move Git directory");
    symlink(&admin, &link).expect("link checkout to its Git directory");

    let warm = root.join("warm");
    let original = fs::metadata(&parent).expect("inspect parent").permissions();
    fs::set_permissions(&parent, fs::Permissions::from_mode(0)).expect("deny traversal");
    let denied = std::panic::catch_unwind(|| {
        match fs::metadata(&link) {
            // Privileged processes bypass mode bits. Hide the same target instead.
            Ok(_) => {
                fs::set_permissions(&parent, original.clone()).expect("restore parent for rename");
                fs::rename(&admin, &hidden).expect("hide Git directory");
            }
            Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied),
        }
        assert_build(&checkout, &warm, &[], "unknown", false);
    });
    fs::set_permissions(&parent, original).expect("restore parent traversal");
    if hidden.exists() {
        fs::rename(hidden, &admin).expect("restore Git directory");
    }
    if let Err(panic) = denied {
        std::panic::resume_unwind(panic);
    }

    assert_build(&checkout, &warm, &[], &sha, false);
    assert_build(&checkout, &root.join("clean"), &[], &sha, false);
    assert_build(&checkout, &warm, &[], &sha, true);
}

#[test]
fn cargo_build_keeps_gits_protected_ownership_policy() {
    let fixture = Fixture::new("checkout-ownership");
    let root = fixture.path();
    let source = root.join("source");
    package(&source);
    git(&source, &["init", "-q"]);
    let sha = commit(&source, "source");
    assert_build(
        &source,
        &root.join("untrusted"),
        &[("GIT_TEST_ASSUME_DIFFERENT_OWNER", Path::new("1"))],
        "unknown",
        false,
    );

    assert_build(
        &source,
        &root.join("untrusted"),
        &[
            ("GIT_TEST_ASSUME_DIFFERENT_OWNER", Path::new("1")),
            ("GIT_CONFIG_COUNT", Path::new("1")),
            ("GIT_CONFIG_KEY_0", Path::new("safe.directory")),
            ("GIT_CONFIG_VALUE_0", source.as_path()),
        ],
        &sha,
        false,
    );
}

#[cfg(unix)]
#[test]
fn cargo_tracks_a_worktree_with_unrepresentable_git_watch_paths() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let fixture = Fixture::new("non-utf8");
    let root = fixture.path();
    let checkout = root.join("checkout");
    // APFS requires UTF-8 names. A newline also exceeds Cargo's line protocol.
    let name: &[u8] = if cfg!(target_os = "linux") {
        b"main-\xff"
    } else {
        b"main-\ncheckout"
    };
    let main = root.join(OsStr::from_bytes(name));
    fs::create_dir(&main).expect("create checkout with unrepresentable Git watch path");
    git(&main, &["init", "-q"]);
    let first = commit(&main, "initial");
    git(
        &main,
        &[
            "worktree",
            "add",
            "--detach",
            checkout.to_str().expect("UTF-8 worktree path"),
        ],
    );
    package(&checkout);
    let warm = root.join("target");
    assert_build(&checkout, &warm, &[], &first, false);
    let second = commit(&checkout, "advance linked HEAD");
    assert_build(&checkout, &warm, &[], &second, false);
}

#[cfg(unix)]
#[test]
fn carriage_return_at_end_of_git_dir_does_not_select_a_sibling_watch() {
    let fixture = Fixture::new("carriage-return");
    let root = fixture.path();
    let source = root.join("source");
    package(&source);
    git(&source, &["init", "-q"]);
    let first = commit(&source, "first");
    let admin = root.join("admin\r");
    fs::rename(source.join(".git"), &admin).expect("move Git directory");
    // A final slash keeps Git from interpreting the directory's CR as CRLF.
    fs::write(
        source.join(".git"),
        format!("gitdir: {}/\n", admin.display()),
    )
    .expect("write gitfile");
    let sibling = root.join("admin");
    let branch = git(&source, &["symbolic-ref", "HEAD"]);
    let watch = sibling.join(&branch);
    fs::create_dir_all(watch.parent().expect("sibling branch parent"))
        .expect("create sibling refs");
    fs::copy(admin.join("HEAD"), sibling.join("HEAD")).expect("copy sibling HEAD");
    fs::copy(admin.join(&branch), watch).expect("copy sibling branch");
    let warm = root.join("target");
    assert_build(&source, &warm, &[], &first, false);
    let next = commit(&source, "advance after build");
    assert_build(&source, &warm, &[], &next, false);
    assert_build(&source, &root.join("fresh"), &[], &next, false);
}

#[test]
fn cargo_retries_a_failed_head_lookup_after_the_ref_recovers() {
    let fixture = Fixture::new("head-recovery");
    let source = fixture.path().join("source");
    package(&source);
    git(&source, &["init", "-q"]);
    let sha = commit(&source, "source");
    let reference = source
        .join(".git")
        .join(git(&source, &["symbolic-ref", "HEAD"]));
    let valid = fs::read(&reference).expect("read valid ref");
    fs::write(&reference, b"unreadable revision\n").expect("invalidate ref");
    let mtime = fs::metadata(&reference)
        .expect("stat failed ref")
        .modified()
        .expect("read ref time");
    let warm = fixture.path().join("warm");
    assert_build(&source, &warm, &[], "unknown", false);
    fs::write(&reference, valid).expect("restore ref");
    fs::File::options()
        .write(true)
        .open(&reference)
        .expect("open restored ref for timestamp update")
        .set_modified(mtime)
        .expect("restore ref time");
    assert_build(&source, &warm, &[], &sha, false);
    assert_build(&source, &fixture.path().join("fresh"), &[], &sha, false);
}

#[test]
fn cargo_recovers_a_nested_checkouts_restored_head() {
    let fixture = Fixture::new("nested-head-recovery");
    let outer = fixture.path();
    let inner = outer.join("inner");
    package(&inner);
    git(outer, &["init", "-q"]);
    commit(outer, "outer");
    git(&inner, &["init", "-q"]);
    let sha = commit(&inner, "inner");
    let head = inner.join(".git/HEAD");
    let valid = fs::read(&head).expect("read inner HEAD");
    fs::write(&head, b"invalid HEAD\n").expect("invalidate inner HEAD");
    let warm = outer.join("warm");
    assert_build(&inner, &warm, &[], "unknown", false);
    fs::write(head, valid).expect("restore inner HEAD");
    assert_build(&inner, &warm, &[], &sha, false);
    assert_build(&inner, &outer.join("fresh"), &[], &sha, false);
    assert_build(&inner, &warm, &[], &sha, true);
}

#[test]
fn each_git_lookup_rejects_results_from_an_enclosing_checkout() {
    let fixture = Fixture::new("enclosing-lookup");
    git(fixture.path(), &["init", "-q"]);
    commit(fixture.path(), "outer");
    let inner = fixture.path().join("inner");
    fs::create_dir(&inner).expect("create inner source directory");
    assert!(super::git_rev_parse(&inner, &["--short=8", "HEAD"]).is_none());
    assert!(checkout_dirs(&inner).is_none());
}

#[cfg(unix)]
#[test]
fn cargo_refreshes_after_head_becomes_a_symlink() {
    for linked in [false, true] {
        let fixture = Fixture::new("head-conversion");
        let root = fixture.path();
        let source = root.join("source");
        package(&source);
        git(&source, &["init", "-q"]);
        let first = commit(&source, "first");
        git(&source, &["branch", "first"]);
        let second = commit(&source, "second");
        assert_ne!(first, second);
        let source = if linked {
            let checkout = root.join("linked");
            git(
                &source,
                &[
                    "worktree",
                    "add",
                    "-b",
                    "linked",
                    checkout.to_str().expect("UTF-8 fixture path"),
                ],
            );
            package(&checkout);
            checkout
        } else {
            source
        };
        let warm = root.join("warm");
        assert_build(&source, &warm, &[], &second, false);
        assert_build(&source, &warm, &[], &second, true);

        git(
            &source,
            &[
                "-c",
                "core.preferSymlinkRefs=true",
                "symbolic-ref",
                "HEAD",
                "refs/heads/first",
            ],
        );
        let (git_dir, common_dir) =
            checkout_dirs(&source).expect("resolve fixture Git directories");
        assert!(fs::symlink_metadata(git_dir.join("HEAD"))
            .expect("inspect converted HEAD")
            .file_type()
            .is_symlink());
        assert_eq!(git(&source, &["rev-parse", "--short=8", "HEAD"]), first);
        assert_build(&source, &root.join("clean"), &[], &first, false);
        assert_build(&source, &warm, &[], &first, false);
        assert_build(&source, &warm, &[], &first, true);

        // Existing reflogs would also invalidate the admin-directory watch.
        git(&source, &["config", "core.logAllRefUpdates", "false"]);
        fs::remove_file(git_dir.join("logs/HEAD")).expect("remove HEAD reflog");
        fs::remove_file(common_dir.join("logs/refs/heads/first")).expect("remove branch reflog");
        assert_build(&source, &warm, &[], &first, false);
        assert_build(&source, &warm, &[], &first, true);
        let next = commit(&source, "advance converted HEAD without reflogs");
        assert_build(&source, &warm, &[], &next, false);
        assert_build(&source, &root.join("clean-advanced"), &[], &next, false);
        assert_build(&source, &warm, &[], &next, true);
    }
}
