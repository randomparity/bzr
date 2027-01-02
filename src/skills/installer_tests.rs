#![expect(clippy::panic, clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};

use super::{
    acquire_destination_lock, destinations_for, install_with_ops, preview_with_ops, read_pid_bytes,
    DestinationLock, FileOperations, InstallRequest, PreviewOutcome, PID_MARKER_MAX_BYTES,
    SENTINEL_MAX_BYTES,
};
use crate::cli::AgentTarget;
use crate::commands::skills::InstallScope;
use crate::error::BzrError;
use crate::output::resources::skills::{DestinationPreview, PreviewAction, UnverifiedCheck};
use crate::skills::embedded;

const SKILL: &str = "bzr-bulk-triage";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Failure {
    None,
    Write,
    TargetToAside,
    UnreadableMoveSource,
    DetachedDespiteError,
    ActivatedDespiteError,
    RestoredDespiteError,
    OccupiedAfterDetach,
    MissingAside,
    UnreadableAside,
    UnreadableDetachedSentinel,
    UnreadableTarget,
    FileAtDetach,
    #[cfg(unix)]
    LinkAtDetach,
    Activate,
    Restore,
    ApplyPermissions,
    #[cfg(windows)]
    SecondVolumeWithoutAcls,
    RemoveAside,
    RemoveStage,
    FinalCheck,
    LaterSkillAfterWarning,
    ReleaseLock,
    ReleaseHandoff,
    RaceForeign,
    RaceForeignAtAside,
    DestinationCreateRace,
    DestinationCreateRaceFile,
    DestinationCreateRaceSymlink,
    MountAtTarget,
    MountAtAside,
    MountCheckError,
    MountCheckErrorAtAside,
}

struct TestOps {
    failures: BTreeSet<Failure>,
    triggered: BTreeSet<Failure>,
    successor: Option<DestinationLock>,
    renames: usize,
    payload_removals: usize,
}

impl TestOps {
    fn new(failure: Failure) -> Self {
        if failure == Failure::None {
            return Self::with_failures(&[]);
        }
        Self::with_failures(&[failure])
    }

    fn with_failures(failures: &[Failure]) -> Self {
        Self {
            failures: failures.iter().copied().collect(),
            triggered: BTreeSet::new(),
            successor: None,
            renames: 0,
            payload_removals: 0,
        }
    }

    fn fail_once(&mut self, failure: Failure) -> std::io::Result<()> {
        if self.failures.contains(&failure) && self.triggered.insert(failure) {
            return Err(std::io::Error::other(format!("injected {failure:?}")));
        }
        Ok(())
    }

    fn swap_before_detach(&mut self, from: &Path) -> std::io::Result<()> {
        if self.failures.contains(&Failure::RaceForeignAtAside)
            && self.triggered.insert(Failure::RaceForeignAtAside)
        {
            fs::remove_dir_all(from)?;
            fs::create_dir(from)?;
            fs::write(from.join("foreign.txt"), b"foreign bytes")?;
        }
        if self.failures.contains(&Failure::FileAtDetach) {
            fs::remove_dir_all(from)?;
            fs::write(from, b"foreign file")?;
        }
        #[cfg(unix)]
        if self.failures.contains(&Failure::LinkAtDetach) {
            fs::remove_dir_all(from)?;
            std::os::unix::fs::symlink("missing-referent", from)?;
        }
        Ok(())
    }
}

impl FileOperations for TestOps {
    #[cfg(windows)]
    fn require_persistent_acls(&mut self, destination: &Path) -> std::io::Result<()> {
        if destination.ends_with(Path::new(".claude/skills")) {
            self.fail_once(Failure::SecondVolumeWithoutAcls)?;
        }
        super::StdFileOperations.require_persistent_acls(destination)
    }

    fn apply_destination_permissions(&mut self, target: &Path) -> std::io::Result<()> {
        self.fail_once(Failure::ApplyPermissions)?;
        super::StdFileOperations.apply_destination_permissions(target)
    }

    fn create_dir(&mut self, path: &Path) -> std::io::Result<()> {
        let race = [
            Failure::DestinationCreateRace,
            Failure::DestinationCreateRaceFile,
            Failure::DestinationCreateRaceSymlink,
        ]
        .into_iter()
        .find(|failure| self.failures.contains(failure) && self.triggered.insert(*failure));
        if let Some(race) = race {
            match race {
                Failure::DestinationCreateRace => fs::create_dir(path)?,
                Failure::DestinationCreateRaceFile => fs::write(path, b"foreign bytes")?,
                #[cfg(unix)]
                Failure::DestinationCreateRaceSymlink => {
                    std::os::unix::fs::symlink(path.parent().unwrap(), path)?;
                }
                #[cfg(not(unix))]
                Failure::DestinationCreateRaceSymlink => unreachable!(),
                _ => unreachable!(),
            }
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "injected concurrent directory creation",
            ));
        }
        fs::create_dir(path)
    }

    fn write_new(&mut self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        self.fail_once(Failure::Write)?;
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(bytes)
    }

    fn symlink_metadata(&mut self, path: &Path) -> std::io::Result<fs::Metadata> {
        if self.renames > 0 && path.ends_with(SKILL) {
            self.fail_once(Failure::UnreadableMoveSource)?;
        }
        if path.ends_with(SKILL) {
            self.fail_once(Failure::UnreadableTarget)?;
        }
        if self.renames > 0
            && path.ends_with("aside")
            && self.failures.contains(&Failure::UnreadableAside)
        {
            return Err(std::io::Error::other("injected unreadable aside"));
        }
        if path.ends_with(Path::new("aside").join(super::SENTINEL)) {
            self.fail_once(Failure::UnreadableDetachedSentinel)?;
        }
        fs::symlink_metadata(path)
    }

    fn rename(&mut self, from: &Path, to: &Path) -> std::io::Result<()> {
        self.renames += 1;
        if to.ends_with("aside") {
            if from.ends_with(SKILL) {
                self.swap_before_detach(from)?;
            }
            self.fail_once(Failure::TargetToAside)?;
            fs::rename(from, to)?;
            if self.failures.contains(&Failure::OccupiedAfterDetach) {
                fs::create_dir(from)?;
                fs::write(from.join("keep"), b"occupant")?;
            }
            if self.failures.contains(&Failure::MissingAside) {
                fs::rename(to, to.with_file_name("displaced"))?;
            }
            return self.fail_once(Failure::DetachedDespiteError);
        }
        if from.ends_with("stage") {
            self.fail_once(Failure::Activate)?;
            fs::rename(from, to)?;
            return self.fail_once(Failure::ActivatedDespiteError);
        }
        if !from.ends_with("aside") {
            return Err(std::io::Error::other(format!(
                "unexpected test rename from '{}' to '{}'",
                from.display(),
                to.display()
            )));
        }
        self.fail_once(Failure::Restore)?;
        fs::rename(from, to)?;
        self.fail_once(Failure::RestoredDespiteError)
    }

    fn remove_dir_all(&mut self, path: &Path) -> std::io::Result<()> {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        if name.starts_with(".bzr-skill.lock.release.")
            && self.failures.contains(&Failure::ReleaseHandoff)
            && self.triggered.insert(Failure::ReleaseHandoff)
        {
            let destination = path
                .parent()
                .ok_or_else(|| std::io::Error::other("lock cleanup path has no parent"))?;
            self.successor = Some(
                acquire_destination_lock(destination)
                    .map_err(|error| std::io::Error::other(error.to_string()))?,
            );
        }
        if name == "stage" || name == "aside" {
            self.payload_removals += 1;
        }
        if name == "aside" {
            self.fail_once(Failure::RemoveAside)?;
        } else if name == "stage" {
            self.fail_once(Failure::RemoveStage)?;
        } else if name.starts_with(".bzr-skill.lock") {
            self.fail_once(Failure::ReleaseLock)?;
        }
        fs::remove_dir_all(path)
    }

    fn mount_boundary(&mut self, root: &Path) -> std::io::Result<Option<PathBuf>> {
        let detached = root.ends_with("aside");
        if self.failures.contains(&Failure::MountAtAside) && detached
            || self.failures.contains(&Failure::MountAtTarget) && !detached
        {
            return Ok(Some(root.join("mounted")));
        }
        if self.failures.contains(&Failure::MountCheckError) && !detached
            || self.failures.contains(&Failure::MountCheckErrorAtAside) && detached
        {
            return Err(std::io::Error::other("injected mount check error"));
        }
        super::mount_boundary::find(root)
    }

    fn before_final_target_check(&mut self, target: &Path) -> std::io::Result<()> {
        self.fail_once(Failure::FinalCheck)?;
        if self.triggered.contains(&Failure::RemoveAside) {
            self.fail_once(Failure::LaterSkillAfterWarning)?;
        }
        if self.failures.contains(&Failure::RaceForeign)
            && self.triggered.insert(Failure::RaceForeign)
            && target.ends_with(SKILL)
        {
            if target.exists() {
                fs::remove_dir_all(target)?;
            }
            fs::create_dir(target)?;
            fs::write(target.join("foreign.txt"), b"foreign bytes")?;
        }
        Ok(())
    }
}

fn request(root: &Path, agent: AgentTarget) -> InstallRequest {
    InstallRequest {
        agent,
        scope: InstallScope::Project(root.to_path_buf()),
        home: None,
    }
}

fn destination(root: &Path) -> PathBuf {
    root.join(".agents/skills")
}

fn target(root: &Path) -> PathBuf {
    destination(root).join(SKILL)
}

fn sentinel(skill: &str) -> String {
    format!(
        concat!(
            "managed-by: bzr-skill\n",
            "installed-skill: {}\n",
            "source-version: test\n",
            "source-commit: abc\n"
        ),
        skill
    )
}

fn installed_sentinel(skill: &str) -> String {
    format!(
        "managed-by: bzr-skill\ninstalled-skill: {skill}\nsource-version: {}\nsource-commit: {}\n",
        env!("CARGO_PKG_VERSION"),
        env!("BZR_GIT_SHA")
    )
}

fn embedded_file_bytes(skill: &str, relative: &str) -> &'static [u8] {
    let path = format!("{skill}/{relative}");
    embedded::files()
        .iter()
        .find(|file| file.relative_path == path)
        .unwrap()
        .bytes
}

fn assert_installed_skill_bytes(root: &Path, skill: &str) {
    let installed = destination(root).join(skill);
    assert_eq!(
        fs::read(installed.join("SKILL.md")).unwrap(),
        embedded_file_bytes(skill, "SKILL.md")
    );
    assert_eq!(
        fs::read(installed.join(".bzr-skill-managed")).unwrap(),
        installed_sentinel(skill).as_bytes()
    );
}

fn residual_paths(destination: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut paths = fs::read_dir(destination)
        .unwrap()
        .collect::<std::io::Result<Vec<_>>>()
        .unwrap()
        .into_iter()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    paths.sort();
    paths
}

fn only_residual_path(destination: &Path, prefix: &str) -> PathBuf {
    let paths = residual_paths(destination, prefix);
    assert_eq!(paths.len(), 1, "expected one {prefix} residual: {paths:?}");
    paths.into_iter().next().unwrap()
}

fn residual_workspace(destination: &Path) -> PathBuf {
    only_residual_path(destination, ".bzr-skill.work.")
}

fn expected_skill_snapshot(skill: &str) -> BTreeMap<PathBuf, (String, Vec<u8>)> {
    let mut expected = BTreeMap::new();
    let prefix = format!("{skill}/");
    for file in embedded::files() {
        let Some(relative) = file.relative_path.strip_prefix(&prefix) else {
            continue;
        };
        let relative = PathBuf::from(relative);
        let mut directory = PathBuf::new();
        if let Some(parent) = relative.parent() {
            for component in parent.components() {
                directory.push(component);
                expected.insert(directory.clone(), ("dir".into(), Vec::new()));
            }
        }
        expected.insert(relative, ("file".into(), file.bytes.to_vec()));
    }
    expected.insert(
        PathBuf::from(".bzr-skill-managed"),
        ("file".into(), installed_sentinel(skill).into_bytes()),
    );
    expected
}

fn create_owned(root: &Path, skill: &str) -> PathBuf {
    let target = destination(root).join(skill);
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join(".bzr-skill-managed"), sentinel(skill)).unwrap();
    fs::write(target.join("old.txt"), b"old bytes").unwrap();
    target
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, (String, Vec<u8>)> {
    fn walk(root: &Path, path: &Path, snapshot: &mut BTreeMap<PathBuf, (String, Vec<u8>)>) {
        let mut entries = fs::read_dir(path)
            .unwrap()
            .collect::<std::io::Result<Vec<_>>>()
            .unwrap();
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            let path = entry.path();
            let relative = path.strip_prefix(root).unwrap().to_path_buf();
            let metadata = fs::symlink_metadata(&path).unwrap();
            if metadata.file_type().is_symlink() {
                snapshot.insert(
                    relative,
                    (
                        "symlink".into(),
                        fs::read_link(&path)
                            .unwrap()
                            .as_os_str()
                            .as_encoded_bytes()
                            .to_vec(),
                    ),
                );
            } else if metadata.is_dir() {
                snapshot.insert(relative, ("dir".into(), Vec::new()));
                walk(root, &path, snapshot);
            } else {
                snapshot.insert(relative, ("file".into(), fs::read(&path).unwrap()));
            }
        }
    }

    let mut result = BTreeMap::new();
    walk(root, root, &mut result);
    result
}

fn run(root: &Path, failure: Failure) -> crate::error::Result<super::InstallOutcome> {
    install_with_ops(
        request(root, AgentTarget::Standard),
        &mut TestOps::with_failures(&[failure]),
    )
}

#[test]
fn maps_every_agent_for_project_and_global_scopes_without_duplicate_all_destinations() {
    let root = Path::new("/tmp/example-root");
    for scope in [
        InstallScope::Project(root.to_path_buf()),
        InstallScope::Global,
    ] {
        for agent in [AgentTarget::Standard, AgentTarget::Bob, AgentTarget::Codex] {
            let destinations = destinations_for(agent, &scope, Some(root)).unwrap();
            assert_eq!(destinations.len(), 1);
            assert_eq!(destinations[0].layout, "agents");
            assert_eq!(destinations[0].path, root.join(".agents/skills"));
        }
        let claude = destinations_for(AgentTarget::Claude, &scope, Some(root)).unwrap();
        assert_eq!(claude.len(), 1);
        assert_eq!(claude[0].layout, "claude");
        let all = destinations_for(AgentTarget::All, &scope, Some(root)).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].layout, "agents");
        assert_eq!(all[1].layout, "claude");
    }
}

#[test]
fn global_scope_requires_a_home_directory() {
    let error = destinations_for(AgentTarget::Codex, &InstallScope::Global, None).unwrap_err();
    assert!(error.to_string().contains("home directory"));
}

#[test]
fn destination_creation_race_reinspects_the_concurrently_created_directory() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut ops = TestOps::new(Failure::DestinationCreateRace);

    let outcome = install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops).unwrap();

    assert!(ops.triggered.contains(&Failure::DestinationCreateRace));
    assert_eq!(outcome.destinations[0].installed, embedded::skill_names());
    assert!(destination(temp.path()).is_dir());
}

#[test]
fn destination_creation_race_rejects_and_preserves_a_concurrently_created_file() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut ops = TestOps::new(Failure::DestinationCreateRaceFile);

    let error =
        install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops).unwrap_err();

    assert!(ops.triggered.contains(&Failure::DestinationCreateRaceFile));
    assert!(error.to_string().contains("not a directory"));
    assert_eq!(
        fs::read(temp.path().join(".agents")).unwrap(),
        b"foreign bytes"
    );
}

#[cfg(unix)]
#[test]
fn destination_creation_race_rejects_and_preserves_a_concurrently_created_symlink() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut ops = TestOps::new(Failure::DestinationCreateRaceSymlink);

    let error =
        install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops).unwrap_err();

    assert!(ops
        .triggered
        .contains(&Failure::DestinationCreateRaceSymlink));
    assert!(error.to_string().contains("symbolic link"));
    assert!(fs::symlink_metadata(temp.path().join(".agents"))
        .unwrap()
        .file_type()
        .is_symlink());
}

#[test]
fn installs_all_embedded_files_and_replaces_owned_content_idempotently() {
    let temp = tempfile::TempDir::new().unwrap();
    create_owned(temp.path(), SKILL);

    let first = run(temp.path(), Failure::None).unwrap();
    let second = run(temp.path(), Failure::None).unwrap();

    assert_eq!(first.destinations[0].installed, embedded::skill_names());
    assert_eq!(second.destinations, first.destinations);
    assert!(target(temp.path()).join("SKILL.md").is_file());
    assert!(target(temp.path()).join(".bzr-skill-managed").is_file());
    assert!(!target(temp.path()).join("old.txt").exists());
}

#[test]
fn shared_sentinel_verdicts() {
    let fixtures =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("agent-skills/tests/fixtures/sentinels");
    let target = tempfile::tempdir().unwrap();
    for (group, owned) in [("valid", true), ("invalid", false), ("rust-only", true)] {
        let mut cases = fs::read_dir(fixtures.join(group)).unwrap().peekable();
        assert!(
            cases.peek().is_some(),
            "empty sentinel fixture group {group}"
        );
        for fixture in cases {
            let fixture = fixture.unwrap();
            let name = fixture.file_name();
            let skill = name.to_str().unwrap();
            fs::copy(fixture.path(), target.path().join(super::SENTINEL)).unwrap();
            let actual =
                super::has_valid_sentinel(target.path(), skill, &mut super::StdFileOperations)
                    .unwrap();
            assert_eq!(actual, owned, "{group}/{skill}");
        }
    }
}

#[test]
fn accepts_posix_lf_and_powershell_bom_crlf_sentinels_with_unknown_fields() {
    for bytes in [
        sentinel(SKILL).into_bytes(),
        format!(
            concat!(
                "\u{feff}managed-by: bzr-skill\r\n",
                "installed-skill: {}\r\n",
                "source-version: test\r\n",
                "source-commit: abc\r\n",
                "future-field: accepted\r\n"
            ),
            SKILL
        )
        .into_bytes(),
    ] {
        let temp = tempfile::TempDir::new().unwrap();
        let target = create_owned(temp.path(), SKILL);
        fs::write(target.join(".bzr-skill-managed"), bytes).unwrap();
        run(temp.path(), Failure::None).unwrap();
        assert!(target.join("SKILL.md").is_file());
    }
}

fn sentinel_with_size(size: usize) -> Vec<u8> {
    let mut bytes = sentinel(SKILL).into_bytes();
    let prefix = b"future-field: ";
    let value_len = size - bytes.len() - prefix.len() - 1;
    bytes.extend_from_slice(prefix);
    bytes.extend(std::iter::repeat_n(b'x', value_len));
    bytes.push(b'\n');
    assert_eq!(bytes.len(), size);
    bytes
}

#[test]
fn accepts_an_ownership_sentinel_at_the_size_limit() {
    let temp = tempfile::TempDir::new().unwrap();
    let target = create_owned(temp.path(), SKILL);
    fs::write(
        target.join(".bzr-skill-managed"),
        sentinel_with_size(SENTINEL_MAX_BYTES),
    )
    .unwrap();

    run(temp.path(), Failure::None).unwrap();

    assert_installed_skill_bytes(temp.path(), SKILL);
}

#[test]
fn refuses_a_sentinel_one_byte_over_the_limit_without_tree_changes() {
    let temp = tempfile::TempDir::new().unwrap();
    let target = create_owned(temp.path(), SKILL);
    let sentinel_path = target.join(".bzr-skill-managed");
    let bytes = sentinel_with_size(SENTINEL_MAX_BYTES + 1);
    fs::write(&sentinel_path, &bytes).unwrap();

    let error = run(temp.path(), Failure::None).unwrap_err();

    assert!(error.to_string().contains("foreign"));
    assert_eq!(fs::read(sentinel_path).unwrap(), bytes);
    assert_eq!(fs::read(target.join("old.txt")).unwrap(), b"old bytes");
}

#[test]
fn refuses_a_large_sparse_sentinel_without_changing_it_or_its_target() {
    let temp = tempfile::TempDir::new().unwrap();
    let target = create_owned(temp.path(), SKILL);
    let sentinel_path = target.join(".bzr-skill-managed");
    let mut file = OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&sentinel_path)
        .unwrap();
    file.write_all(b"managed-by: bzr-skill\n").unwrap();
    #[cfg(unix)]
    let oversized = 1024 * 1024 * 1024;
    #[cfg(not(unix))]
    let oversized = 64 * 1024;
    file.set_len(oversized).unwrap();
    file.seek(SeekFrom::End(-1)).unwrap();
    file.write_all(b"z").unwrap();
    drop(file);

    let error = run(temp.path(), Failure::None).unwrap_err();

    assert!(error.to_string().contains("foreign"));
    assert_eq!(fs::metadata(&sentinel_path).unwrap().len(), oversized);
    let mut file = File::open(sentinel_path).unwrap();
    file.seek(SeekFrom::End(-1)).unwrap();
    let mut last = [0_u8; 1];
    file.read_exact(&mut last).unwrap();
    assert_eq!(last, [b'z']);
    assert_eq!(fs::read(target.join("old.txt")).unwrap(), b"old bytes");
}

#[test]
fn refuses_every_malformed_or_mismatched_ownership_sentinel_without_tree_changes() {
    let cases = [
        ("missing", None),
        ("empty", Some("")),
        (
            "wrong-manager",
            Some(concat!(
                "managed-by: other\n",
                "installed-skill: bzr-bulk-triage\n",
                "source-version: x\n",
                "source-commit: y\n"
            )),
        ),
        (
            "duplicate-manager",
            Some(concat!(
                "managed-by: bzr-skill\n",
                "managed-by: bzr-skill\n",
                "installed-skill: bzr-bulk-triage\n",
                "source-version: x\n",
                "source-commit: y\n"
            )),
        ),
        (
            "missing-field",
            Some("managed-by: bzr-skill\ninstalled-skill: bzr-bulk-triage\nsource-version: x\n"),
        ),
        (
            "empty-field",
            Some(concat!(
                "managed-by: bzr-skill\n",
                "installed-skill: bzr-bulk-triage\n",
                "source-version: \n",
                "source-commit: y\n"
            )),
        ),
        (
            "wrong-skill",
            Some(concat!(
                "managed-by: bzr-skill\n",
                "installed-skill: other\n",
                "source-version: x\n",
                "source-commit: y\n"
            )),
        ),
        (
            "malformed",
            Some(concat!(
                "managed-by:bzr-skill\n",
                "installed-skill: bzr-bulk-triage\n",
                "source-version: x\n",
                "source-commit: y\n"
            )),
        ),
        (
            "extra-trailing-newline",
            Some(concat!(
                "managed-by: bzr-skill\n",
                "installed-skill: bzr-bulk-triage\n",
                "source-version: x\n",
                "source-commit: y\n\n"
            )),
        ),
        (
            "bare-trailing-carriage-return",
            Some(concat!(
                "managed-by: bzr-skill\n",
                "installed-skill: bzr-bulk-triage\n",
                "source-version: x\n",
                "source-commit: y\r"
            )),
        ),
    ];

    for (name, contents) in cases {
        let temp = tempfile::TempDir::new().unwrap();
        let target = create_owned(temp.path(), SKILL);
        let sentinel_path = target.join(".bzr-skill-managed");
        if let Some(contents) = contents {
            fs::write(&sentinel_path, contents).unwrap();
        } else {
            fs::remove_file(&sentinel_path).unwrap();
        }
        let before = snapshot(temp.path());
        let error = run(temp.path(), Failure::None).unwrap_err();
        assert!(error.to_string().contains("foreign"), "{name}: {error}");
        assert_eq!(snapshot(temp.path()), before, "{name}");
    }
}

#[cfg(unix)]
#[test]
fn refuses_symlink_and_directory_sentinels_without_tree_changes() {
    use std::os::unix::fs::symlink;

    for sentinel_kind in ["symlink", "directory"] {
        let temp = tempfile::TempDir::new().unwrap();
        let target = create_owned(temp.path(), SKILL);
        let sentinel_path = target.join(".bzr-skill-managed");
        fs::remove_file(&sentinel_path).unwrap();
        if sentinel_kind == "symlink" {
            fs::write(target.join("sentinel-source"), sentinel(SKILL)).unwrap();
            symlink("sentinel-source", &sentinel_path).unwrap();
        } else {
            fs::create_dir(&sentinel_path).unwrap();
        }
        let before = snapshot(temp.path());
        assert!(run(temp.path(), Failure::None).is_err());
        assert_eq!(snapshot(temp.path()), before);
    }
}

#[cfg(unix)]
#[test]
fn refuses_symlinks_at_each_destination_component_and_target() {
    use std::os::unix::fs::symlink;

    for component in [
        ".agents",
        ".agents/skills",
        ".agents/skills/bzr-bulk-triage",
    ] {
        let temp = tempfile::TempDir::new().unwrap();
        let external = tempfile::TempDir::new().unwrap();
        let link = temp.path().join(component);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(external.path(), &link).unwrap();
        let before = snapshot(temp.path());
        let error = run(temp.path(), Failure::None).unwrap_err();
        assert!(
            error.to_string().contains("symbolic link"),
            "{component}: {error}"
        );
        assert_eq!(snapshot(temp.path()), before);
    }
}

#[cfg(unix)]
#[test]
fn refuses_symlinks_in_the_claude_destination_layout() {
    use std::os::unix::fs::symlink;

    for component in [
        ".claude",
        ".claude/skills",
        ".claude/skills/bzr-bulk-triage",
    ] {
        let temp = tempfile::TempDir::new().unwrap();
        let external = tempfile::TempDir::new().unwrap();
        let link = temp.path().join(component);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(external.path(), &link).unwrap();
        let before = snapshot(temp.path());
        let error = install_with_ops(
            request(temp.path(), AgentTarget::Claude),
            &mut TestOps::new(Failure::None),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("symbolic link"),
            "{component}: {error}"
        );
        assert_eq!(snapshot(temp.path()), before);
    }
}

#[cfg(unix)]
#[test]
fn refuses_an_unreadable_ownership_sentinel_and_preserves_its_bytes() {
    use std::os::unix::fs::PermissionsExt as _;

    let temp = tempfile::TempDir::new().unwrap();
    let target = create_owned(temp.path(), SKILL);
    let sentinel_path = target.join(".bzr-skill-managed");
    let original = fs::read(&sentinel_path).unwrap();
    fs::set_permissions(&sentinel_path, fs::Permissions::from_mode(0o000)).unwrap();

    let result = run(temp.path(), Failure::None);

    let mode = fs::symlink_metadata(&sentinel_path)
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    fs::set_permissions(&sentinel_path, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(result.is_err());
    assert_eq!(mode, 0);
    assert_eq!(fs::read(&sentinel_path).unwrap(), original);
    assert_eq!(fs::read(target.join("old.txt")).unwrap(), b"old bytes");
}

#[test]
fn lock_protocol_handles_absent_transient_live_dead_and_malformed_pid_files() {
    let temp = tempfile::TempDir::new().unwrap();
    let destination = temp.path().join("skills");
    fs::create_dir(&destination).unwrap();
    let mut ops = TestOps::new(Failure::None);

    let mut guard = acquire_destination_lock(&destination).unwrap();
    assert!(guard.path().join("pid").is_file());
    let Err(contention) = acquire_destination_lock(&destination) else {
        panic!("a live lock must prevent acquisition");
    };
    assert!(contention.to_string().contains("by a live bzr process"));
    guard.release(&mut ops).unwrap();

    let lock = destination.join(".bzr-skill.lock");
    fs::create_dir(&lock).unwrap();
    assert!(acquire_destination_lock(&destination).is_err());
    fs::write(lock.join("pid"), b"").unwrap();
    assert!(acquire_destination_lock(&destination).is_err());
    fs::write(lock.join("pid"), b"not-a-pid\n").unwrap();
    assert!(acquire_destination_lock(&destination).is_err());
    fs::write(lock.join("pid"), b"999999999\n").unwrap();
    let mut guard = acquire_destination_lock(&destination).unwrap();
    guard.release(&mut ops).unwrap();
}

#[cfg(windows)]
#[test]
fn releasing_an_old_marker_leaves_the_current_windows_generation_untouched() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut old = acquire_destination_lock(temp.path()).unwrap();
    let marker = old.path().join("pid");
    fs::rename(&marker, temp.path().join("detached-marker")).unwrap();
    fs::write(&marker, b"current marker").unwrap();

    let err = old.release(&mut TestOps::new(Failure::None)).unwrap_err();

    assert!(err.to_string().contains("changed"));
    assert_eq!(fs::read(marker).unwrap(), b"current marker");
}

#[cfg(windows)]
#[test]
fn windows_release_preserves_nonempty_canonical_lock_and_detached_marker() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut guard = acquire_destination_lock(temp.path()).unwrap();
    let extra = guard.path().join("extra");
    fs::write(&extra, b"extra bytes").unwrap();

    let err = guard.release(&mut TestOps::new(Failure::None)).unwrap_err();

    assert!(err.to_string().contains("old marker retained"));
    assert_eq!(fs::read(extra).unwrap(), b"extra bytes");
    let cleanup = fs::read_dir(temp.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path != guard.path())
        .unwrap();
    assert_eq!(
        fs::read_to_string(cleanup.join("pid")).unwrap().trim_end(),
        std::process::id().to_string()
    );
}

#[test]
fn stale_pid_validation_reads_the_locked_file() {
    let temp = tempfile::tempdir().unwrap();
    let pid = temp.path().join("pid");
    fs::write(&pid, b"123\n").unwrap();
    let empty = tempfile::tempfile().unwrap();
    empty.lock().unwrap();

    let err = super::validate_locked_pid(&empty, &pid, temp.path()).unwrap_err();

    assert!(err.to_string().contains("empty or malformed PID"));
    assert_eq!(fs::read(pid).unwrap(), b"123\n");
}

#[cfg(windows)]
#[test]
fn all_windows_volumes_are_checked_before_any_destination_lock() {
    let temp = tempfile::tempdir().unwrap();
    let original = create_owned(temp.path(), SKILL);
    let before = snapshot(&original);
    let existing = destination(temp.path()).join(super::LOCK_DIRECTORY);
    fs::create_dir(&existing).unwrap();
    fs::write(existing.join("pid"), b"123\n").unwrap();
    let second = temp.path().join(".claude/skills");
    let mut ops = TestOps::new(Failure::SecondVolumeWithoutAcls);

    let error = install_with_ops(request(temp.path(), AgentTarget::All), &mut ops).unwrap_err();

    assert!(error.to_string().contains("check destination ACL support"));
    assert!(error.to_string().contains(&second.display().to_string()));
    assert_eq!(fs::read(existing.join("pid")).unwrap(), b"123\n");
    assert!(fs::read_dir(second).unwrap().next().is_none());
    assert_eq!(snapshot(&original), before);
}

#[test]
fn oversized_pid_markers_are_refused_without_changing_the_lock_tree() {
    // Unix extends this fixture sparsely. NTFS can allocate the entire file.
    #[cfg(unix)]
    let oversized = 1 << 40;
    #[cfg(not(unix))]
    let oversized = 64 * 1024;

    for marker_size in [PID_MARKER_MAX_BYTES as u64 + 1, oversized] {
        let temp = tempfile::TempDir::new().unwrap();
        let destination = temp.path().join("skills");
        let lock = destination.join(".bzr-skill.lock");
        let pid_path = lock.join("pid");
        fs::create_dir_all(&lock).unwrap();
        let pid_file = File::create(&pid_path).unwrap();
        pid_file.set_len(marker_size).unwrap();
        drop(pid_file);

        let Err(error) = acquire_destination_lock(&destination) else {
            panic!("oversized PID marker must be refused");
        };

        assert!(error.to_string().contains("exceeds the maximum"));
        assert!(lock.is_dir());
        assert_eq!(fs::symlink_metadata(&pid_path).unwrap().len(), marker_size);
    }
}

#[test]
fn pid_marker_growth_during_read_is_bounded_and_preserves_the_lock_tree() {
    let temp = tempfile::TempDir::new().unwrap();
    let lock = temp.path().join(".bzr-skill.lock");
    let pid_path = lock.join("pid");
    let exact_limit_marker = format!("{}\n", u32::MAX).into_bytes();
    assert_eq!(exact_limit_marker.len(), PID_MARKER_MAX_BYTES);
    fs::create_dir(&lock).unwrap();
    fs::write(&pid_path, &exact_limit_marker).unwrap();
    let mut grown_marker = exact_limit_marker.clone();
    grown_marker.push(b'0');

    let error = read_pid_bytes(std::io::Cursor::new(grown_marker), &pid_path, &lock).unwrap_err();

    assert!(error.to_string().contains("exceeds the maximum"));
    assert!(lock.is_dir());
    assert_eq!(fs::read(&pid_path).unwrap(), exact_limit_marker);
}

#[test]
fn pid_open_error_preserves_read_and_write_failure_classes() {
    let temp = tempfile::tempdir().unwrap();
    let marker = temp.path().join("pid");
    let denied = || std::io::Error::from(std::io::ErrorKind::PermissionDenied);

    let unreadable = super::pid_open_error(temp.path(), &marker, denied());
    assert!(matches!(unreadable, BzrError::DataIntegrity(_)));
    assert!(unreadable.to_string().contains("only after verifying"));

    fs::write(&marker, b"123\n").unwrap();
    let unwritable = super::pid_open_error(temp.path(), &marker, denied());
    assert!(matches!(unwritable, BzrError::Io(_)));
    assert_eq!(fs::read(marker).unwrap(), b"123\n");
}

#[test]
fn pid_marker_read_failure_keeps_integrity_error_and_preserves_the_lock_tree() {
    struct FailingReader;

    impl std::io::Read for FailingReader {
        fn read(&mut self, _buffer: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("injected PID read failure"))
        }
    }

    let temp = tempfile::TempDir::new().unwrap();
    let lock = temp.path().join(".bzr-skill.lock");
    let pid_path = lock.join("pid");
    fs::create_dir(&lock).unwrap();
    fs::write(&pid_path, b"999999999\n").unwrap();

    let error = read_pid_bytes(FailingReader, &pid_path, &lock).unwrap_err();

    let BzrError::DataIntegrity(message) = error else {
        panic!("PID read failure must remain a data-integrity error");
    };
    assert!(message.contains("missing or unreadable"));
    assert!(lock.is_dir());
    assert_eq!(fs::read(&pid_path).unwrap(), b"999999999\n");
}

#[test]
fn exact_limit_pid_marker_still_allows_stale_lock_recovery() {
    let temp = tempfile::TempDir::new().unwrap();
    let destination = temp.path().join("skills");
    let lock = destination.join(".bzr-skill.lock");
    let marker = format!("{}\n", u32::MAX);
    assert_eq!(marker.len(), PID_MARKER_MAX_BYTES);
    fs::create_dir_all(&lock).unwrap();
    fs::write(lock.join("pid"), marker).unwrap();

    let mut guard = acquire_destination_lock(&destination).unwrap();

    guard.release(&mut TestOps::new(Failure::None)).unwrap();
}

#[test]
fn stale_lock_with_extra_file_or_directory_is_preserved() {
    for extra_name in ["foreign-file", "foreign-directory"] {
        let temp = tempfile::TempDir::new().unwrap();
        let destination = temp.path().join("skills");
        let lock = destination.join(".bzr-skill.lock");
        fs::create_dir_all(&lock).unwrap();
        fs::write(lock.join("pid"), b"999999999\n").unwrap();
        let extra = lock.join(extra_name);
        if extra_name == "foreign-file" {
            fs::write(&extra, b"foreign bytes").unwrap();
        } else {
            fs::create_dir(&extra).unwrap();
            fs::write(extra.join("nested"), b"nested foreign bytes").unwrap();
        }

        let Err(error) = acquire_destination_lock(&destination) else {
            panic!("lock with extra entry must be refused");
        };

        assert!(error.to_string().contains("unexpected entry"));
        assert_eq!(fs::read(lock.join("pid")).unwrap(), b"999999999\n");
        if extra_name == "foreign-file" {
            assert_eq!(fs::read(extra).unwrap(), b"foreign bytes");
        } else {
            assert_eq!(
                fs::read(extra.join("nested")).unwrap(),
                b"nested foreign bytes"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn stale_lock_with_extra_symlink_is_preserved() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::TempDir::new().unwrap();
    let destination = temp.path().join("skills");
    let lock = destination.join(".bzr-skill.lock");
    let outside = temp.path().join("outside");
    fs::create_dir_all(&lock).unwrap();
    fs::write(lock.join("pid"), b"999999999\n").unwrap();
    fs::write(&outside, b"outside bytes").unwrap();
    symlink(&outside, lock.join("foreign-link")).unwrap();

    let Err(error) = acquire_destination_lock(&destination) else {
        panic!("lock with extra symlink must be refused");
    };

    assert!(error.to_string().contains("unexpected entry"));
    assert_eq!(fs::read(lock.join("pid")).unwrap(), b"999999999\n");
    assert_eq!(fs::read(&outside).unwrap(), b"outside bytes");
    assert_eq!(fs::read_link(lock.join("foreign-link")).unwrap(), outside);
}

#[cfg(unix)]
#[test]
fn lock_protocol_refuses_symlinked_lock_directory_and_pid_file() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::TempDir::new().unwrap();
    let destination = temp.path().join("skills");
    let outside = temp.path().join("outside");
    fs::create_dir(&destination).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("pid"), b"123\n").unwrap();
    let lock = destination.join(".bzr-skill.lock");
    symlink(&outside, &lock).unwrap();
    let Err(error) = acquire_destination_lock(&destination) else {
        panic!("symlinked lock directory must be refused");
    };
    assert!(error.to_string().contains("symbolic link"));
    assert_eq!(fs::read(outside.join("pid")).unwrap(), b"123\n");

    fs::remove_file(&lock).unwrap();
    fs::create_dir(&lock).unwrap();
    symlink(outside.join("pid"), lock.join("pid")).unwrap();
    let Err(error) = acquire_destination_lock(&destination) else {
        panic!("symlinked lock PID must be refused");
    };
    assert!(error.to_string().contains("symbolic link"));
    assert_eq!(fs::read(outside.join("pid")).unwrap(), b"123\n");
}

#[test]
fn later_lock_contention_releases_the_first_sorted_destination_lock() {
    let temp = tempfile::TempDir::new().unwrap();
    let agents = temp.path().join(".agents/skills");
    let claude = temp.path().join(".claude/skills");
    fs::create_dir_all(&agents).unwrap();
    fs::create_dir_all(&claude).unwrap();
    let held = acquire_destination_lock(&claude).unwrap();

    let error = install_with_ops(
        request(temp.path(), AgentTarget::All),
        &mut TestOps::new(Failure::None),
    )
    .unwrap_err();

    assert!(error.to_string().contains("by a live bzr process"));
    assert!(!agents.join(".bzr-skill.lock").exists());
    assert!(held.path().exists());
}

#[test]
fn lock_release_cannot_remove_a_successor_lock_generation() {
    let temp = tempfile::TempDir::new().unwrap();
    let destination = temp.path().join("skills");
    fs::create_dir(&destination).unwrap();
    let mut original = acquire_destination_lock(&destination).unwrap();
    let mut ops = TestOps::with_failures(&[Failure::ReleaseHandoff]);

    original.release(&mut ops).unwrap();

    let mut successor = ops.successor.take().unwrap();
    assert!(destination.join(".bzr-skill.lock").is_dir());
    let Err(contention) = acquire_destination_lock(&destination) else {
        panic!("successor lock must prevent acquisition");
    };
    assert!(
        contention.to_string().ends_with(" by a live bzr process"),
        "{contention}"
    );
    successor.release(&mut TestOps::new(Failure::None)).unwrap();
}

#[test]
fn write_and_target_to_aside_failures_preserve_the_original_and_remove_stage() {
    for failure in [Failure::Write, Failure::TargetToAside] {
        let temp = tempfile::TempDir::new().unwrap();
        create_owned(temp.path(), SKILL);
        let before = snapshot(temp.path());
        let error = run(temp.path(), failure).unwrap_err();
        assert!(error.to_string().contains("installed before failure: none"));
        assert_eq!(snapshot(temp.path()), before);
    }
}

#[test]
fn first_install_activation_failure_leaves_no_target_and_reports_stage_cleanup() {
    let temp = tempfile::TempDir::new().unwrap();
    let error = run(temp.path(), Failure::Activate).unwrap_err();
    assert!(error.to_string().contains("activate"));
    assert!(error
        .to_string()
        .contains(&target(temp.path()).display().to_string()));
    assert!(!target(temp.path()).exists());
    assert!(residual_paths(&destination(temp.path()), ".bzr-skill.work.").is_empty());
}

#[test]
fn activation_failure_restores_existing_owned_target() {
    let temp = tempfile::TempDir::new().unwrap();
    create_owned(temp.path(), SKILL);
    let before = snapshot(temp.path());
    let error = run(temp.path(), Failure::Activate).unwrap_err();

    assert!(error.to_string().contains("restored previous content"));
    assert_eq!(snapshot(temp.path()), before);
    assert!(residual_paths(&destination(temp.path()), ".bzr-skill.work.").is_empty());
}

#[test]
fn failed_restore_retains_authoritative_aside_and_stage_recovery_paths() {
    let temp = tempfile::TempDir::new().unwrap();
    create_owned(temp.path(), SKILL);
    let mut ops = TestOps::with_failures(&[Failure::Activate, Failure::Restore]);
    let error =
        install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops).unwrap_err();
    let message = error.to_string();
    let aside = residual_workspace(&destination(temp.path())).join("aside");
    let stage = residual_workspace(&destination(temp.path())).join("stage");

    assert!(message.contains("restore failed"));
    assert!(message.contains(&aside.display().to_string()));
    assert!(message.contains(&stage.display().to_string()));
    assert!(!target(temp.path()).exists());
    assert_eq!(fs::read(aside.join("old.txt")).unwrap(), b"old bytes");
    assert_eq!(
        fs::read(aside.join(".bzr-skill-managed")).unwrap(),
        sentinel(SKILL).as_bytes()
    );
    assert_eq!(
        fs::read(stage.join("SKILL.md")).unwrap(),
        embedded_file_bytes(SKILL, "SKILL.md")
    );
    assert_eq!(
        fs::read(stage.join(".bzr-skill-managed")).unwrap(),
        installed_sentinel(SKILL).as_bytes()
    );
}

#[test]
fn mount_below_target_refuses_replacement_before_detach() {
    for failure in [Failure::MountAtTarget, Failure::MountCheckError] {
        let temp = tempfile::TempDir::new().unwrap();
        let target = create_owned(temp.path(), SKILL);
        let error = run(temp.path(), failure).unwrap_err();
        let reason = if failure == Failure::MountAtTarget {
            format!("'{}' is on another mount", target.join("mounted").display())
        } else {
            "cannot inspect mounts: injected mount check error".to_owned()
        };

        assert!(matches!(error, BzrError::DataIntegrity(_)), "{error}");
        let message = error.to_string();
        assert!(
            message.contains(&format!(
                "refusing skill target '{}': cannot establish mount-free ownership",
                target.display()
            )),
            "{message}"
        );
        assert!(message.contains(&reason), "{message}");
        assert_eq!(fs::read(target.join("old.txt")).unwrap(), b"old bytes");
        assert!(residual_paths(&destination(temp.path()), ".bzr-skill.work.").is_empty());
    }
}

#[test]
fn mount_below_detached_backup_retains_it_after_commit() {
    for failure in [Failure::MountAtAside, Failure::MountCheckErrorAtAside] {
        assert_backup_retained_after_commit(failure);
    }
}

fn assert_backup_retained_after_commit(failure: Failure) {
    let temp = tempfile::TempDir::new().unwrap();
    create_owned(temp.path(), SKILL);
    let outcome = run(temp.path(), failure).unwrap();
    let aside = residual_workspace(&destination(temp.path())).join("aside");
    let reason = if failure == Failure::MountAtAside {
        format!("'{}' is on another mount", aside.join("mounted").display())
    } else {
        "cannot inspect mounts: injected mount check error".to_owned()
    };

    assert_eq!(outcome.destinations[0].installed, embedded::skill_names());
    assert_eq!(outcome.warnings.len(), 1);
    let warning = &outcome.warnings[0];
    assert!(
        warning.contains(&format!(
            "replacement committed; retained previous skill at '{}'",
            aside.display()
        )),
        "{warning}"
    );
    assert!(warning.contains(&reason), "{warning}");
    assert_installed_skill_bytes(temp.path(), SKILL);
    assert_eq!(fs::read(aside.join("old.txt")).unwrap(), b"old bytes");
}

#[test]
fn aside_cleanup_failure_keeps_new_target_and_old_aside_bytes() {
    let temp = tempfile::TempDir::new().unwrap();
    create_owned(temp.path(), SKILL);
    let outcome = run(temp.path(), Failure::RemoveAside).unwrap();
    let aside = residual_workspace(&destination(temp.path())).join("aside");

    assert_eq!(outcome.destinations[0].installed, embedded::skill_names());
    assert_eq!(outcome.warnings.len(), 1);
    assert!(outcome.warnings[0].contains(&aside.display().to_string()));
    assert_installed_skill_bytes(temp.path(), SKILL);
    assert_eq!(fs::read(aside.join("old.txt")).unwrap(), b"old bytes");
    assert_eq!(
        fs::read(aside.join(".bzr-skill-managed")).unwrap(),
        sentinel(SKILL).as_bytes()
    );
}

#[test]
fn permission_warnings_preserve_installation_and_independent_backup_cleanup() {
    for (existing, cleanup_fails) in [(false, false), (true, false), (true, true)] {
        let temp = tempfile::tempdir().unwrap();
        if existing {
            create_owned(temp.path(), SKILL);
        }
        let mut ops = TestOps::new(Failure::ApplyPermissions);
        if cleanup_fails {
            ops.failures.insert(Failure::RemoveAside);
        }
        let outcome =
            install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops).unwrap();
        assert_installed_skill_bytes(temp.path(), SKILL);
        assert_eq!(outcome.warnings.len(), 1 + usize::from(cleanup_fails));
        let dest = destination(temp.path());
        assert!(outcome.warnings[0].contains(&dest.join(SKILL).display().to_string()));
        assert!(outcome.warnings[0].contains("injected ApplyPermissions"));
        if cleanup_fails {
            let backup = residual_workspace(&dest).join("aside");
            assert!(outcome.warnings[1].contains(&backup.display().to_string()));
            assert_eq!(fs::read(backup.join("old.txt")).unwrap(), b"old bytes");
        } else {
            assert!(fs::read_dir(&dest).unwrap().all(|entry| {
                !entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".bzr-skill.")
            }));
        }
    }
}

#[test]
fn failure_after_committed_cleanup_warning_reports_both() {
    let temp = tempfile::tempdir().unwrap();
    create_owned(temp.path(), SKILL);
    let mut ops = TestOps::with_failures(&[Failure::RemoveAside, Failure::LaterSkillAfterWarning]);
    let error = install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops)
        .unwrap_err()
        .to_string();
    let backup = residual_workspace(&destination(temp.path())).join("aside");
    assert!(error.contains("injected LaterSkillAfterWarning"));
    assert!(error.contains(&backup.display().to_string()));
    assert_eq!(fs::read(backup.join("old.txt")).unwrap(), b"old bytes");
}

#[test]
fn lock_release_failure_keeps_installed_target_and_owned_detached_lock() {
    let temp = tempfile::TempDir::new().unwrap();
    let outcome = run(temp.path(), Failure::ReleaseLock).unwrap();
    let detached = only_residual_path(&destination(temp.path()), ".bzr-skill.lock.release.");

    assert_eq!(outcome.destinations[0].installed, embedded::skill_names());
    assert_eq!(outcome.warnings.len(), 1);
    assert!(outcome.warnings[0].contains(&detached.display().to_string()));
    for skill in embedded::skill_names() {
        assert_installed_skill_bytes(temp.path(), skill);
    }
    assert!(!destination(temp.path()).join(".bzr-skill.lock").exists());
    assert_eq!(
        fs::read(detached.join("pid")).unwrap(),
        format!("{}\n", std::process::id()).as_bytes()
    );
    let mut successor = acquire_destination_lock(&destination(temp.path())).unwrap();
    successor.release(&mut TestOps::new(Failure::None)).unwrap();
    assert!(detached.is_dir());
}

#[test]
fn stage_cleanup_failure_reports_the_residual_stage_path() {
    let temp = tempfile::TempDir::new().unwrap();
    let mut ops = TestOps::with_failures(&[Failure::FinalCheck, Failure::RemoveStage]);
    let error =
        install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops).unwrap_err();
    let stage = residual_workspace(&destination(temp.path())).join("stage");
    let expected_detail = format!(
        "could not remove residual stage '{}': injected RemoveStage",
        stage.display()
    );

    assert!(error.to_string().contains(&expected_detail));
    assert!(!target(temp.path()).exists());
    assert!(!residual_workspace(&destination(temp.path()))
        .join("aside")
        .exists());
    assert_eq!(snapshot(&stage), expected_skill_snapshot(SKILL));
}

#[test]
fn final_recheck_preserves_foreign_bytes_introduced_after_authoritative_pass() {
    let temp = tempfile::TempDir::new().unwrap();
    let error = run(temp.path(), Failure::RaceForeign).unwrap_err();
    assert!(error.to_string().contains("foreign"));
    assert_eq!(
        fs::read(target(temp.path()).join("foreign.txt")).unwrap(),
        b"foreign bytes"
    );
}

#[test]
fn post_check_foreign_swap_is_restored_without_activation_or_residuals() {
    let temp = tempfile::TempDir::new().unwrap();
    create_owned(temp.path(), SKILL);

    let error = run(temp.path(), Failure::RaceForeignAtAside).unwrap_err();

    assert!(error.to_string().contains("foreign"));
    assert!(error.to_string().contains("restored foreign content"));
    assert_eq!(
        fs::read(target(temp.path()).join("foreign.txt")).unwrap(),
        b"foreign bytes"
    );
    assert!(!target(temp.path()).join("SKILL.md").exists());
    assert!(residual_paths(&destination(temp.path()), ".bzr-skill.work.").is_empty());
}

#[test]
fn failed_post_check_foreign_restore_retains_both_recovery_paths_and_bytes() {
    let temp = tempfile::TempDir::new().unwrap();
    create_owned(temp.path(), SKILL);
    let mut ops = TestOps::with_failures(&[Failure::RaceForeignAtAside, Failure::Restore]);

    let error =
        install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops).unwrap_err();
    let message = error.to_string();
    let aside = residual_workspace(&destination(temp.path())).join("aside");
    let stage = residual_workspace(&destination(temp.path())).join("stage");

    assert!(message.contains("foreign"));
    assert!(message.contains("restore failed"));
    assert!(message.contains(&aside.display().to_string()));
    assert!(message.contains(&stage.display().to_string()));
    assert!(!target(temp.path()).exists());
    assert_eq!(
        fs::read(aside.join("foreign.txt")).unwrap(),
        b"foreign bytes"
    );
    assert_eq!(snapshot(&stage), expected_skill_snapshot(SKILL));
}

#[test]
fn ambiguous_detach_preserves_stage_and_aside_without_activation() {
    let temp = tempfile::TempDir::new().unwrap();
    create_owned(temp.path(), SKILL);
    let mut ops = TestOps::new(Failure::DetachedDespiteError);
    let error =
        install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops).unwrap_err();
    assert_eq!((ops.renames, ops.payload_removals), (1, 0));
    let workspace = residual_workspace(&destination(temp.path()));
    assert!(error.to_string().contains("injected DetachedDespiteError"));
    assert_eq!(
        snapshot(&workspace.join("stage")),
        expected_skill_snapshot(SKILL)
    );
    assert_eq!(
        fs::read(workspace.join("aside/old.txt")).unwrap(),
        b"old bytes"
    );
    assert!(!target(temp.path()).exists());
}

#[test]
fn workspace_reservation_preserves_existing_entries() {
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("reserved");
    super::transaction::reserve_workspace(&workspace).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(
            fs::metadata(&workspace).unwrap().permissions().mode() & 0o077,
            0
        );
    }
    fs::write(workspace.join("keep"), b"original").unwrap();
    let error = super::transaction::reserve_workspace(&workspace).unwrap_err();
    assert!(error
        .to_string()
        .contains("reserve private skill workspace"));
    assert_eq!(fs::read(workspace.join("keep")).unwrap(), b"original");
}

#[cfg(target_os = "linux")]
#[test]
fn linux_reservation_requires_current_owner_and_no_group_or_other_access() {
    use std::os::unix::fs::PermissionsExt as _;

    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("reservation");
    let owner = rustix::process::geteuid().as_raw();
    for mode in [0o700, 0o2700, 0] {
        fs::create_dir(&workspace).unwrap();
        fs::set_permissions(&workspace, fs::Permissions::from_mode(mode)).unwrap();
        super::transaction::verify_linux_reservation(&workspace, owner).unwrap();
        fs::remove_dir(&workspace).unwrap();
    }
    for (mode, expected_owner) in [(0o750, owner), (0o701, owner), (0o700, owner ^ 1)] {
        fs::create_dir(&workspace).unwrap();
        fs::set_permissions(&workspace, fs::Permissions::from_mode(mode)).unwrap();
        let err = super::transaction::verify_linux_reservation(&workspace, expected_owner)
            .unwrap_err()
            .to_string();
        assert!(err.contains("select a destination supporting private user-owned directories"));
        assert!(!workspace.exists());
    }
    fs::write(&workspace, b"ordinary fixture").unwrap();
    let err = super::transaction::verify_linux_reservation(&workspace, owner)
        .unwrap_err()
        .to_string();
    assert!(err.contains("remove empty skill reservation"));
    assert_eq!(fs::read(&workspace).unwrap(), b"ordinary fixture");
    fs::remove_file(&workspace).unwrap();
    let err = super::transaction::verify_linux_reservation(&workspace, owner)
        .unwrap_err()
        .to_string();
    assert!(err.contains("cannot verify private reservation"));
    assert!(err.contains("remove empty skill reservation"));
}

#[test]
fn unreadable_target_at_inspect_cleans_the_stage_and_preserves_the_original() {
    let temp = tempfile::tempdir().unwrap();
    create_owned(temp.path(), SKILL);
    let before = snapshot(temp.path());
    let mut ops = TestOps::new(Failure::UnreadableTarget);
    let error =
        install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops).unwrap_err();
    assert!(error.to_string().contains("injected UnreadableTarget"));
    assert_eq!((ops.renames, ops.payload_removals), (0, 1));
    assert_eq!(snapshot(temp.path()), before);
}

#[test]
fn uncertain_recheck_preserves_the_workspace_and_reports_observed_locations() {
    for (fault, observation) in [
        (Failure::MissingAside, "absent"),
        (
            Failure::UnreadableAside,
            "uninspectable: injected unreadable aside",
        ),
        (Failure::UnreadableDetachedSentinel, "present"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        create_owned(temp.path(), SKILL);
        let mut ops = TestOps::new(fault);
        let error = install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops)
            .unwrap_err()
            .to_string();
        let workspace = residual_workspace(&destination(temp.path()));
        let aside = workspace.join("aside");
        let stage = workspace.join("stage");
        assert!(
            error.contains(&format!("aside '{}' ({observation})", aside.display())),
            "{error}"
        );
        assert!(error.contains(&format!("stage '{}' (present)", stage.display())));
        assert!(error.contains(&format!(
            "target '{}' (absent)",
            target(temp.path()).display()
        )));
        assert_eq!((ops.renames, ops.payload_removals), (1, 0));
        assert_eq!(snapshot(&stage), expected_skill_snapshot(SKILL));
        let retained = if fault == Failure::MissingAside {
            workspace.join("displaced")
        } else {
            aside
        };
        assert_eq!(fs::read(retained.join("old.txt")).unwrap(), b"old bytes");
    }
}

#[test]
fn ambiguous_activation_preserves_the_committed_bytes_and_any_aside() {
    for existing in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        if existing {
            create_owned(temp.path(), SKILL);
        }
        let mut ops = TestOps::new(Failure::ActivatedDespiteError);
        let error = install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops)
            .unwrap_err()
            .to_string();
        let workspace = residual_workspace(&destination(temp.path()));
        assert!(error.contains("injected ActivatedDespiteError"));
        assert!(error.contains(&format!(
            "target '{}' (present)",
            target(temp.path()).display()
        )));
        assert!(error.contains(&format!(
            "stage '{}' (absent)",
            workspace.join("stage").display()
        )));
        assert_installed_skill_bytes(temp.path(), SKILL);
        assert_eq!(ops.renames, if existing { 2 } else { 1 });
        assert_eq!(ops.payload_removals, 0);
        if existing {
            assert_eq!(
                fs::read(workspace.join("aside/old.txt")).unwrap(),
                b"old bytes"
            );
        } else {
            assert!(!workspace.join("aside").exists());
        }
    }
}

#[test]
fn ambiguous_restore_reports_both_errors_and_the_actual_recovery_locations() {
    let temp = tempfile::tempdir().unwrap();
    let target = create_owned(temp.path(), SKILL);
    let before = snapshot(&target);
    let mut ops = TestOps::with_failures(&[Failure::Activate, Failure::RestoredDespiteError]);
    let error = install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops)
        .unwrap_err()
        .to_string();
    let workspace = residual_workspace(&destination(temp.path()));
    assert!(error.contains("injected Activate"));
    assert!(error.contains("injected RestoredDespiteError"));
    assert!(error.contains(&format!(
        "aside '{}' (absent)",
        workspace.join("aside").display()
    )));
    assert!(error.contains(&format!("target '{}' (present)", target.display())));
    assert_eq!(snapshot(&target), before);
    assert_eq!(
        snapshot(&workspace.join("stage")),
        expected_skill_snapshot(SKILL)
    );
    assert_eq!((ops.renames, ops.payload_removals), (3, 0));
}

#[test]
fn occupied_target_blocks_both_activation_and_restoration_without_nesting() {
    let temp = tempfile::tempdir().unwrap();
    create_owned(temp.path(), SKILL);
    let mut ops = TestOps::new(Failure::OccupiedAfterDetach);
    let error = install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops)
        .unwrap_err()
        .to_string();
    let workspace = residual_workspace(&destination(temp.path()));
    let target = target(temp.path());
    assert!(error.contains("activate staged skill"));
    assert!(error.contains("restore failed"));
    assert!(error.contains("occupied"));
    assert_eq!((ops.renames, ops.payload_removals), (1, 0));
    assert_eq!(fs::read(target.join("keep")).unwrap(), b"occupant");
    assert_eq!(fs::read_dir(&target).unwrap().count(), 1);
    assert_eq!(
        snapshot(&workspace.join("stage")),
        expected_skill_snapshot(SKILL)
    );
    assert_eq!(
        fs::read(workspace.join("aside/old.txt")).unwrap(),
        b"old bytes"
    );
}

#[test]
fn regular_file_is_preserved_at_inspection_and_after_detach() {
    let temp = tempfile::tempdir().unwrap();
    let skill_target = target(temp.path());
    fs::create_dir_all(destination(temp.path())).unwrap();
    fs::write(&skill_target, b"foreign file").unwrap();
    let error = run(temp.path(), Failure::None).unwrap_err();
    assert!(error.to_string().contains("not a directory"));
    assert_eq!(fs::read(&skill_target).unwrap(), b"foreign file");

    fs::remove_file(&skill_target).unwrap();
    create_owned(temp.path(), SKILL);
    let error = run(temp.path(), Failure::FileAtDetach).unwrap_err();
    assert!(error.to_string().contains("restored foreign content"));
    assert_eq!(fs::read(skill_target).unwrap(), b"foreign file");
    assert!(residual_paths(&destination(temp.path()), ".bzr-skill.work.").is_empty());
}

#[cfg(unix)]
#[test]
fn dangling_link_is_restored_as_a_link_and_refused_at_initial_inspection() {
    let temp = tempfile::tempdir().unwrap();
    let target = create_owned(temp.path(), SKILL);
    let error = run(temp.path(), Failure::LinkAtDetach).unwrap_err();
    assert!(error.to_string().contains("restored foreign content"));
    assert_eq!(
        fs::read_link(&target).unwrap(),
        Path::new("missing-referent")
    );
    let before = snapshot(temp.path());
    let error = run(temp.path(), Failure::None).unwrap_err();
    assert!(error.to_string().contains("symbolic link"));
    assert_eq!(snapshot(temp.path()), before);
}

#[cfg(windows)]
#[test]
fn refuses_directory_junction_even_with_valid_sentinel_at_referent() {
    let temp = tempfile::tempdir().unwrap();
    let target = create_owned(temp.path(), SKILL);
    let outside = temp.path().join("referent");
    fs::rename(&target, &outside).unwrap();
    let status = std::process::Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J", SKILL, "..\\..\\referent"])
        .current_dir(destination(temp.path()))
        .status()
        .unwrap();
    assert!(status.success());
    let before = snapshot(&outside);
    let error = run(temp.path(), Failure::None).unwrap_err();
    assert!(error.to_string().contains("reparse point"));
    assert!(super::is_link(&fs::symlink_metadata(&target).unwrap()));
    assert_eq!(snapshot(&outside), before);
}

#[test]
fn unreadable_source_after_rename_error_preserves_even_if_a_later_read_succeeds() {
    let temp = tempfile::tempdir().unwrap();
    let target = create_owned(temp.path(), SKILL);
    let original = snapshot(&target);
    let mut ops = TestOps::with_failures(&[Failure::TargetToAside, Failure::UnreadableMoveSource]);
    let error = install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops)
        .unwrap_err()
        .to_string();
    let workspace = residual_workspace(&destination(temp.path()));
    assert!(error.contains("injected TargetToAside"));
    assert!(error.contains("uninspectable: injected UnreadableMoveSource"));
    assert!(error.contains(&format!("target '{}' (present)", target.display())));
    assert_eq!(snapshot(&target), original);
    assert_eq!(
        snapshot(&workspace.join("stage")),
        expected_skill_snapshot(SKILL)
    );
    assert!(!workspace.join("aside").exists());
    assert_eq!((ops.renames, ops.payload_removals), (1, 0));
}

#[cfg(windows)]
#[test]
fn original_permissions_and_nested_bytes_survive_restore_and_retention() {
    fn observe(root: &Path, prepare: bool) -> Vec<u8> {
        let script = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("agent-skills/tests/original-permissions.ps1");
        let mut command = std::process::Command::new("powershell.exe");
        command
            .env_remove("PSModulePath")
            .args(["-NoProfile", "-NonInteractive", "-File"])
            .arg(script)
            .arg("-Root")
            .arg(root);
        if prepare {
            command.arg("-Prepare");
        }
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(!output.stdout.is_empty());
        output.stdout
    }

    for retained in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let original = create_owned(temp.path(), SKILL);
        let before = observe(&original, true);
        let mut ops = TestOps::new(Failure::Activate);
        if retained {
            ops.failures.insert(Failure::Restore);
        }
        let error =
            install_with_ops(request(temp.path(), AgentTarget::Standard), &mut ops).unwrap_err();
        let location = if retained {
            let aside = residual_workspace(&destination(temp.path())).join("aside");
            assert!(error.to_string().contains(&aside.display().to_string()));
            aside
        } else {
            assert!(error.to_string().contains("restored previous content"));
            original
        };
        assert_eq!(observe(&location, false), before);
    }
}

#[cfg(windows)]
#[test]
fn workspace_reservation_blocks_inherited_group_grants_on_windows() {
    let temp = tempfile::tempdir().unwrap();
    let parent = temp.path().join("destination with spaces");
    fs::create_dir(&parent).unwrap();
    let check_acl = |script: &str| {
        let output = std::process::Command::new("powershell.exe")
            .env_remove("PSModulePath")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .current_dir(&parent)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    check_acl(
        r"$ErrorActionPreference = 'Stop'
        $users = [Security.Principal.SecurityIdentifier]'S-1-5-32-545'
        $acl = Get-Acl -LiteralPath .
        $rule = [Security.AccessControl.FileSystemAccessRule]::new(
            $users, 'ReadAndExecute', 'ContainerInherit, ObjectInherit', 'None', 'Allow')
        $acl.AddAccessRule($rule)
        Set-Acl -LiteralPath . -AclObject $acl",
    );

    fs::create_dir(parent.join("ordinary")).unwrap();
    let workspace = parent.join("reserved");
    super::transaction::reserve_workspace(&workspace).unwrap();
    assert!(fs::read_dir(&workspace).unwrap().next().is_none());
    fs::write(workspace.join("fixture"), b"fixture").unwrap();
    check_acl(
        r"$ErrorActionPreference = 'Stop'
        $sid = [Security.Principal.SecurityIdentifier]
        $user = [Security.Principal.WindowsIdentity]::GetCurrent().User
        $ordinary = (Get-Acl -LiteralPath ordinary).GetAccessRules($true, $true, $sid)
        if (!($ordinary | Where-Object {
            $_.IsInherited -and $_.IdentityReference.Value -eq 'S-1-5-32-545'
        })) { throw 'ordinary directory did not inherit the fixture group grant' }
        $acl = Get-Acl -LiteralPath reserved
        if (!$acl.AreAccessRulesProtected) { throw 'workspace DACL is unprotected' }
        foreach ($path in 'reserved', 'reserved/fixture') {
            $rules = (Get-Acl -LiteralPath $path).GetAccessRules($true, $true, $sid)
            if ($rules.Count -ne 1 -or $rules[0].IdentityReference -ne $user -or
                $rules[0].AccessControlType -ne 'Allow' -or
                $rules[0].FileSystemRights -ne 'FullControl') {
                throw ('expected one full-control grant for the installing user on ' + $path)
            }
        }",
    );
}

#[cfg(unix)]
#[test]
fn lock_handoff_releases_despite_duplicate_owner() {
    for explicit in [true, false] {
        let temp = tempfile::tempdir().unwrap();
        let mut owner = acquire_destination_lock(temp.path()).unwrap();
        let _duplicate = owner.pid_file.as_ref().unwrap().try_clone().unwrap();
        let waiter = File::open(owner.path().join("pid")).unwrap();
        if explicit {
            owner.release(&mut TestOps::new(Failure::None)).unwrap();
        } else {
            drop(owner);
        }
        waiter.try_lock().unwrap();
    }
}

#[cfg(unix)]
#[test]
fn lock_handoff_recovery_releases_despite_duplicate_owner() {
    for (marker, change) in [
        ("123", ""),
        ("bad", ""),
        ("123", "missing"),
        ("123", "extra"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let lock = temp.path().join(super::LOCK_DIRECTORY);
        fs::create_dir(&lock).unwrap();
        let pid = lock.join("pid");
        fs::write(&pid, marker).unwrap();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&pid)
            .unwrap();
        let _duplicate = file.try_clone().unwrap();
        let waiter = File::open(&pid).unwrap();
        if change == "extra" {
            fs::write(lock.join("other"), b"foreign").unwrap();
        } else if change == "missing" {
            fs::remove_file(&pid).unwrap();
        }
        let valid = marker == "123" && change.is_empty();
        let result = super::recover_open_lock(&lock, &pid, file);
        assert_eq!(result.is_ok(), valid);
        assert_eq!(lock.exists(), !valid);
        if change == "extra" {
            assert_eq!(fs::read(lock.join("other")).unwrap(), b"foreign");
        }
        waiter.try_lock().unwrap();
    }
}

#[cfg(unix)]
fn open_waiter(destination: &Path) -> (PathBuf, File) {
    let mut owner = acquire_destination_lock(destination).unwrap();
    let lock = owner.path().to_owned();
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(lock.join("pid"))
        .unwrap();
    owner.release(&mut TestOps::new(Failure::None)).unwrap();
    (lock, file)
}

#[cfg(unix)]
#[test]
fn lock_handoff_preserves_empty_successor() {
    use std::os::unix::fs::MetadataExt as _;

    let temp = tempfile::tempdir().unwrap();
    let (lock, file) = open_waiter(temp.path());
    fs::create_dir(&lock).unwrap();
    let directory = File::open(&lock).unwrap();
    let error = super::recover_open_lock(&lock, &lock.join("pid"), file).unwrap_err();
    assert_eq!(
        fs::metadata(&lock).unwrap().ino(),
        directory.metadata().unwrap().ino()
    );
    assert!(fs::read_dir(&lock).unwrap().next().is_none());
    assert!(error.to_string().contains("detach stale destination lock"));
}

#[cfg(unix)]
#[test]
fn lock_handoff_preserves_republished_successor() {
    use std::os::unix::fs::MetadataExt as _;

    let temp = tempfile::tempdir().unwrap();
    let (lock, file) = open_waiter(temp.path());
    let mut successor = acquire_destination_lock(temp.path()).unwrap();
    let pid = lock.join("pid");
    let before = fs::metadata(&pid).unwrap();
    let bytes = fs::read(&pid).unwrap();
    super::recover_open_lock(&lock, &pid, file).unwrap_err();
    assert_eq!(fs::metadata(&pid).unwrap().ino(), before.ino());
    assert_eq!(fs::read(&pid).unwrap(), bytes);
    let Err(error) = acquire_destination_lock(temp.path()) else {
        panic!("successor must still exclude a competing installer");
    };
    assert!(error.to_string().contains("live bzr process"));
    successor.release(&mut TestOps::new(Failure::None)).unwrap();
    assert!(!lock.exists());
}

#[cfg(unix)]
#[test]
fn lock_handoff_refuses_links_to_the_same_file() {
    use std::os::unix::fs::symlink;

    for link_directory in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let mut guard = acquire_destination_lock(temp.path()).unwrap();
        let _duplicate = guard.pid_file.as_ref().unwrap().try_clone().unwrap();
        let waiter = File::open(guard.path().join("pid")).unwrap();
        let lock = guard.path().to_owned();
        let entry = if link_directory {
            lock.clone()
        } else {
            lock.join("pid")
        };
        let original = temp.path().join("original");
        fs::rename(&entry, &original).unwrap();
        symlink(&original, &entry).unwrap();
        guard.release(&mut TestOps::new(Failure::None)).unwrap_err();
        waiter.try_lock().unwrap();
        assert_eq!(fs::read_link(&entry).unwrap(), original);
        assert!(lock.join("pid").is_file());
    }
}

#[cfg(unix)]
#[test]
fn lock_handoff_preserves_successor_on_publication_error() {
    let temp = tempfile::tempdir().unwrap();
    let (lock, file) = open_waiter(temp.path());
    file.try_lock().unwrap();
    let mut successor = acquire_destination_lock(temp.path()).unwrap();
    let failure = std::io::Error::other("sync failed");
    let guard = DestinationLock {
        path: lock.clone(),
        pid_file: Some(file),
    };
    let error = super::publication_error(guard, failure, &mut super::StdFileOperations);
    assert!(error.to_string().contains("sync failed"));
    assert!(lock.join("pid").is_file());
    successor.release(&mut TestOps::new(Failure::None)).unwrap();
}

#[cfg(unix)]
#[test]
fn lock_handoff_cleans_up_failed_publication() {
    let temp = tempfile::tempdir().unwrap();
    let lock = temp.path().join(".bzr-skill.lock");
    fs::create_dir(&lock).unwrap();
    let mut file = File::create(lock.join("pid")).unwrap();
    file.lock().unwrap();
    file.write_all(b"12").unwrap();
    let failure = std::io::Error::other("write failed");
    let guard = DestinationLock {
        path: lock,
        pid_file: Some(file),
    };
    let error = super::publication_error(guard, failure, &mut super::StdFileOperations);
    assert!(error.to_string().contains("write failed"));
    assert!(fs::read_dir(temp.path()).unwrap().next().is_none());
    acquire_destination_lock(temp.path()).unwrap();
}

#[cfg(unix)]
#[test]
fn lock_handoff_preserves_unexpected_entry_on_create_failure() {
    let temp = tempfile::tempdir().unwrap();
    let lock = temp.path().join(".bzr-skill.lock");
    fs::create_dir(&lock).unwrap();
    let pid = lock.join("pid");
    fs::write(&pid, b"occupied").unwrap();
    let Err(error) = super::create_lock_file(lock) else {
        panic!("occupied marker must refuse publication");
    };
    assert_eq!(fs::read(pid).unwrap(), b"occupied");
    assert!(error.to_string().contains("lock cleanup failed"));
}

#[cfg(unix)]
#[test]
fn lock_handoff_reports_residual_path_on_publication_cleanup_failure() {
    let temp = tempfile::tempdir().unwrap();
    let guard = acquire_destination_lock(temp.path()).unwrap();
    let _duplicate = guard.pid_file.as_ref().unwrap().try_clone().unwrap();
    let waiter = File::open(guard.path().join("pid")).unwrap();
    let mut ops = TestOps::new(Failure::ReleaseLock);
    let failure = std::io::Error::other("sync failed");
    let error = super::publication_error(guard, failure, &mut ops);
    waiter.try_lock().unwrap();
    let detached = only_residual_path(temp.path(), ".bzr-skill.lock.release.");
    assert!(error.to_string().contains("sync failed"));
    assert!(error.to_string().contains(&detached.display().to_string()));
}

#[cfg(target_os = "macos")]
#[test]
fn macos_probe_failures_warn_once_and_success_is_silent() {
    use std::os::unix::process::ExitStatusExt as _;
    use std::process::{ExitStatus, Output};

    let destination = Path::new("fixture skills");
    for result in [
        Err(std::io::Error::other("fixture execution failure")),
        Ok(Output {
            status: ExitStatus::from_raw(256),
            stdout: Vec::new(),
            stderr: b"fixture parse failure\nextra diagnostic\n".to_vec(),
        }),
    ] {
        let warning = super::macos_staging_warning(destination, result).unwrap();
        assert_eq!(warning.lines().count(), 1);
        assert!(
            warning.contains("other principals can modify skills installed at 'fixture skills'")
        );
    }
    let success = Output {
        status: ExitStatus::from_raw(0),
        stdout: Vec::new(),
        stderr: Vec::new(),
    };
    assert!(super::macos_staging_warning(destination, Ok(success)).is_none());
}

const DRY_RUN_SUFFIX: &str = "; dry run: nothing was written";

type RefusalCase<'a> = (&'a str, &'a dyn Fn(&Path));
type TreeEntry = ((String, Vec<u8>), std::time::SystemTime, fs::Permissions);

fn tree(root: &Path) -> Vec<(PathBuf, TreeEntry)> {
    let observe = |path: &Path| {
        let metadata = fs::symlink_metadata(path).unwrap();
        (metadata.modified().unwrap(), metadata.permissions())
    };
    let (modified, permissions) = observe(root);
    let mut entries = vec![(
        PathBuf::new(),
        (("root".into(), Vec::new()), modified, permissions),
    )];
    for (path, content) in snapshot(root) {
        let (modified, permissions) = observe(&root.join(&path));
        entries.push((path, (content, modified, permissions)));
    }
    entries
}

fn preview_unchanged(root: &Path, failure: Failure) -> PreviewOutcome {
    let before = tree(root);
    let outcome =
        preview_with_ops(request(root, AgentTarget::All), &mut TestOps::new(failure)).unwrap();
    assert_eq!(tree(root), before);
    outcome
}

fn assert_install_refuses_alike(root: &Path, failure: Failure, outcome: &PreviewOutcome) {
    let refusal = outcome.refusal.as_ref().unwrap();
    let error =
        install_with_ops(request(root, AgentTarget::All), &mut TestOps::new(failure)).unwrap_err();
    assert_eq!(refusal.exit_code(), error.exit_code());
    assert_eq!(refusal.to_string(), format!("{error}{DRY_RUN_SUFFIX}"));
}

fn checks(destination: &DestinationPreview) -> Vec<UnverifiedCheck> {
    destination
        .unverified
        .iter()
        .map(|item| item.check)
        .collect()
}

fn always_unverified(exists: bool) -> Vec<UnverifiedCheck> {
    let mut expected = vec![UnverifiedCheck::WriteAccess];
    if cfg!(target_os = "linux") || !exists {
        expected.push(UnverifiedCheck::StagingPermissions);
    }
    expected
}

#[test]
fn preview_plans_creation_and_replacement_as_the_install_performs_them() {
    let temp = tempfile::TempDir::new().unwrap();
    create_owned(temp.path(), SKILL);

    let outcome = preview_unchanged(temp.path(), Failure::None);

    assert!(outcome.refusal.is_none());
    let [agents, claude] = outcome.destinations.as_slice() else {
        panic!("expected both layouts");
    };
    assert_eq!(agents.action, PreviewAction::Use);
    assert_eq!(claude.action, PreviewAction::Create);
    assert_eq!(checks(agents), always_unverified(true));
    assert_eq!(checks(claude), always_unverified(false));
    for skill in &agents.skills {
        let expected = if skill.name == SKILL {
            PreviewAction::Replace
        } else {
            PreviewAction::Create
        };
        assert_eq!(skill.action, expected, "{}", skill.name);
    }
    assert!(claude
        .skills
        .iter()
        .all(|skill| skill.action == PreviewAction::Create));

    let installed = install_with_ops(
        request(temp.path(), AgentTarget::All),
        &mut TestOps::new(Failure::None),
    )
    .unwrap();
    for (preview, installed) in outcome.destinations.iter().zip(&installed.destinations) {
        assert_eq!(preview.path, installed.path.display().to_string());
        let names: Vec<_> = preview.skills.iter().map(|skill| &skill.name).collect();
        assert_eq!(names, installed.installed.iter().collect::<Vec<_>>());
    }
    let again = preview_unchanged(temp.path(), Failure::None);
    assert!(again.destinations.iter().all(|destination| destination
        .skills
        .iter()
        .all(|skill| skill.action == PreviewAction::Replace)));
}

#[test]
fn preview_reports_a_refused_target_beside_the_others() {
    let foreign_directory = |target: &Path| fs::create_dir(target).unwrap();
    let foreign_file = |target: &Path| fs::write(target, b"foreign").unwrap();
    let mut cases: Vec<RefusalCase> = vec![
        ("ownership sentinel is invalid", &foreign_directory),
        ("target is not a directory", &foreign_file),
    ];
    #[cfg(unix)]
    let link = |target: &Path| std::os::unix::fs::symlink("elsewhere", target).unwrap();
    #[cfg(unix)]
    cases.push(("target is a symbolic link", &link));
    for (reason, prepare) in cases.drain(..) {
        let temp = tempfile::TempDir::new().unwrap();
        fs::create_dir_all(destination(temp.path())).unwrap();
        prepare(&target(temp.path()));

        let outcome = preview_unchanged(temp.path(), Failure::None);

        let agents = &outcome.destinations[0];
        assert_eq!((agents.action, &agents.reason), (PreviewAction::Use, &None));
        for skill in &agents.skills {
            if skill.name == SKILL {
                assert_eq!(skill.action, PreviewAction::Refuse);
                assert!(skill.reason.as_ref().unwrap().contains(reason));
            } else {
                assert_eq!(
                    (skill.action, &skill.reason),
                    (PreviewAction::Create, &None)
                );
            }
        }
        assert_install_refuses_alike(temp.path(), Failure::None, &outcome);
    }
}

#[test]
fn preview_refuses_targets_that_reach_another_mount() {
    for failure in [Failure::MountAtTarget, Failure::MountCheckError] {
        let temp = tempfile::TempDir::new().unwrap();
        create_owned(temp.path(), SKILL);

        let outcome = preview_unchanged(temp.path(), failure);

        let refused = &outcome.destinations[0].skills[0];
        assert_eq!(
            (refused.name.as_str(), refused.action),
            (SKILL, PreviewAction::Refuse)
        );
        let error = run(temp.path(), failure).unwrap_err().to_string();
        let refusal = outcome.refusal.unwrap().to_string();
        // The injected mount is met inside the transaction, which adds its own detail.
        assert!(
            error.starts_with(refusal.strip_suffix(DRY_RUN_SUFFIX).unwrap()),
            "{error}"
        );
    }
}

fn assert_destination_refused(outcome: &PreviewOutcome, reason: &str) {
    let agents = &outcome.destinations[0];
    assert_eq!(agents.action, PreviewAction::Refuse);
    assert!(
        agents.reason.as_ref().unwrap().contains(reason),
        "{agents:?}"
    );
    assert!(agents.unverified.is_empty());
    assert!(agents
        .skills
        .iter()
        .all(|skill| skill.action == PreviewAction::Refuse && skill.reason == agents.reason));
    assert_eq!(outcome.destinations[1].action, PreviewAction::Create);
}

#[test]
fn preview_refuses_a_destination_the_install_cannot_enter() {
    let file = |root: &Path| fs::write(root.join(".agents"), b"file").unwrap();
    let lock_file = |root: &Path| {
        fs::create_dir_all(destination(root)).unwrap();
        fs::write(destination(root).join(".bzr-skill.lock"), b"file").unwrap();
    };
    let lock_without_pid = |root: &Path| {
        fs::create_dir_all(destination(root).join(".bzr-skill.lock")).unwrap();
    };
    let lock_with_extra = |root: &Path| {
        let lock = destination(root).join(".bzr-skill.lock");
        fs::create_dir_all(lock.join("extra")).unwrap();
        fs::write(lock.join("pid"), b"999999999\n").unwrap();
    };
    let mut cases: Vec<RefusalCase> = vec![
        ("is not a directory", &file),
        (
            "lock path is a symbolic link or not a directory",
            &lock_file,
        ),
        ("is missing or unreadable", &lock_without_pid),
        ("unexpected entry", &lock_with_extra),
    ];
    #[cfg(unix)]
    let link = |root: &Path| {
        fs::create_dir(root.join("real")).unwrap();
        std::os::unix::fs::symlink("real", root.join(".agents")).unwrap();
    };
    #[cfg(unix)]
    cases.push(("is a symbolic link", &link));
    for (reason, prepare) in cases.drain(..) {
        let temp = tempfile::TempDir::new().unwrap();
        prepare(temp.path());
        let outcome = preview_unchanged(temp.path(), Failure::None);
        assert_destination_refused(&outcome, reason);
        assert_install_refuses_alike(temp.path(), Failure::None, &outcome);
    }
}

#[cfg(unix)]
#[test]
fn preview_keeps_the_io_exit_code_of_an_unreadable_component() {
    use std::os::unix::fs::PermissionsExt as _;

    let temp = tempfile::TempDir::new().unwrap();
    let agents = temp.path().join(".agents");
    fs::create_dir(&agents).unwrap();
    fs::set_permissions(&agents, fs::Permissions::from_mode(0o000)).unwrap();
    let outcome = preview_with_ops(
        request(temp.path(), AgentTarget::All),
        &mut TestOps::new(Failure::None),
    )
    .unwrap();
    assert_eq!(outcome.refusal.as_ref().unwrap().exit_code(), 6);
    assert_install_refuses_alike(temp.path(), Failure::None, &outcome);
    fs::set_permissions(&agents, fs::Permissions::from_mode(0o700)).unwrap();
    assert_destination_refused(&outcome, "inspect destination component");
}

#[test]
fn preview_leaves_a_held_or_stale_lock_undecided() {
    let temp = tempfile::TempDir::new().unwrap();
    fs::create_dir_all(destination(temp.path())).unwrap();
    let expect_undecided = || {
        let outcome = preview_unchanged(temp.path(), Failure::None);
        assert!(outcome.refusal.is_none());
        let agents = &outcome.destinations[0];
        assert_eq!(agents.action, PreviewAction::Use);
        assert_eq!(agents.unverified[0].check, UnverifiedCheck::Lock);
        assert!(!checks(&outcome.destinations[1]).contains(&UnverifiedCheck::Lock));
    };
    let mut held = acquire_destination_lock(&destination(temp.path())).unwrap();
    #[cfg(unix)]
    expect_undecided();
    held.release(&mut TestOps::new(Failure::None)).unwrap();

    let lock = destination(temp.path()).join(".bzr-skill.lock");
    fs::create_dir(&lock).unwrap();
    for pid in ["999999999\n", "malformed"] {
        fs::write(lock.join("pid"), pid).unwrap();
        expect_undecided();
    }
}

#[test]
fn preview_returns_the_error_the_install_meets_first() {
    let temp = tempfile::TempDir::new().unwrap();
    let agents = destination(temp.path());
    let claude = temp.path().join(".claude/skills");
    fs::create_dir_all(agents.join(".bzr-skill.lock")).unwrap();
    fs::create_dir_all(claude.join(SKILL)).unwrap();

    let outcome = preview_unchanged(temp.path(), Failure::None);

    assert_eq!(outcome.destinations[0].action, PreviewAction::Refuse);
    assert_eq!(
        outcome.destinations[1].skills[0].action,
        PreviewAction::Refuse
    );
    let refusal = outcome.refusal.as_ref().unwrap().to_string();
    assert!(
        refusal.contains("refusing foreign skill target"),
        "{refusal}"
    );
    assert_install_refuses_alike(temp.path(), Failure::None, &outcome);
}

#[cfg(windows)]
#[test]
fn preview_refuses_a_volume_without_persistent_acls() {
    let temp = tempfile::TempDir::new().unwrap();
    fs::create_dir_all(temp.path().join(".claude/skills")).unwrap();
    let outcome = preview_unchanged(temp.path(), Failure::SecondVolumeWithoutAcls);
    assert_eq!(outcome.destinations[1].action, PreviewAction::Refuse);
    assert_install_refuses_alike(temp.path(), Failure::SecondVolumeWithoutAcls, &outcome);
}

#[cfg(target_os = "macos")]
#[test]
fn preview_warns_about_a_shared_macos_destination() {
    let temp = tempfile::TempDir::new().unwrap();
    let agents = destination(temp.path());
    fs::create_dir_all(&agents).unwrap();
    let grant = "everyone allow write,file_inherit,directory_inherit";
    let status = std::process::Command::new("/bin/chmod")
        .args(["+a", grant])
        .arg(&agents)
        .status();
    assert!(status.unwrap().success());

    let outcome = preview_unchanged(temp.path(), Failure::None);

    assert!(outcome.refusal.is_none());
    let [warning] = outcome.warnings.as_slice() else {
        panic!("expected one warning: {:?}", outcome.warnings);
    };
    assert!(warning.contains(&agents.display().to_string()), "{warning}");
}
