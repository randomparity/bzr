//! Safe installation of the skill payload embedded in the running binary.

#[path = "mount_boundary.rs"]
mod mount_boundary;
#[path = "replacement.rs"]
mod replacement;
#[path = "installer_transaction.rs"]
mod transaction;

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::hash::BuildHasher as _;
use std::io::{Read as _, Write as _};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::cli::AgentTarget;
use crate::commands::skills::InstallScope;
use crate::error::{BzrError, Result};
use crate::output::resources::skills::{
    DestinationPreview, PreviewAction, SkillPreview, UnverifiedCheck, UnverifiedItem,
};
use crate::skills::embedded;

pub(crate) const SENTINEL: &str = ".bzr-skill-managed";
// Four current fields need under 1 KiB. 16 KiB leaves ample forward-compatible
// metadata room while bounding reads of an untrusted ownership claim.
pub(crate) const SENTINEL_MAX_BYTES: usize = 16 * 1024;
const LOCK_DIRECTORY: &str = ".bzr-skill.lock";
// A u32 PID needs at most ten decimal digits plus the trailing newline we write.
const PID_MARKER_MAX_BYTES: usize = 11;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub(crate) struct InstallRequest {
    pub(crate) agent: AgentTarget,
    pub(crate) scope: InstallScope,
    pub(crate) home: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstalledDestination {
    pub(crate) layout: &'static str,
    pub(crate) path: PathBuf,
    pub(crate) installed: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InstallOutcome {
    pub(crate) destinations: Vec<InstalledDestination>,
    pub(crate) warnings: Vec<String>,
}

/// The planned actions, and the first error that would stop the installation.
#[derive(Debug)]
pub(crate) struct PreviewOutcome {
    pub(crate) destinations: Vec<DestinationPreview>,
    pub(crate) warnings: Vec<String>,
    pub(crate) refusal: Option<BzrError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedDestination {
    pub(crate) layout: &'static str,
    pub(crate) path: PathBuf,
}

#[cfg(windows)]
#[path = "windows_inheritance.rs"]
mod windows_inheritance;

#[cfg(windows)]
#[path = "windows_workspace.rs"]
mod windows_workspace;

#[cfg(windows)]
#[path = "windows_lock.rs"]
mod windows_lock;

trait FileOperations {
    #[cfg(windows)]
    fn require_persistent_acls(&mut self, destination: &Path) -> std::io::Result<()> {
        windows_workspace::require_persistent_acls(destination)
    }

    fn apply_destination_permissions(&mut self, target: &Path) -> std::io::Result<()> {
        #[cfg(windows)]
        {
            windows_inheritance::apply(target)
        }
        #[cfg(not(windows))]
        {
            let _ = target;
            Ok(())
        }
    }

    fn symlink_metadata(&mut self, path: &Path) -> std::io::Result<fs::Metadata> {
        fs::symlink_metadata(path)
    }

    fn create_dir(&mut self, path: &Path) -> std::io::Result<()>;
    fn write_new(&mut self, path: &Path, bytes: &[u8]) -> std::io::Result<()>;
    fn rename(&mut self, from: &Path, to: &Path) -> std::io::Result<()>;
    fn remove_dir_all(&mut self, path: &Path) -> std::io::Result<()>;

    /// The first entry at or below `root` that another mount owns (ADR 0149).
    fn mount_boundary(&mut self, root: &Path) -> std::io::Result<Option<PathBuf>> {
        mount_boundary::find(root)
    }

    fn before_final_target_check(&mut self, _target: &Path) -> std::io::Result<()> {
        Ok(())
    }
}

struct StdFileOperations;

impl FileOperations for StdFileOperations {
    fn create_dir(&mut self, path: &Path) -> std::io::Result<()> {
        fs::create_dir(path)
    }

    fn write_new(&mut self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(bytes)
    }

    fn rename(&mut self, from: &Path, to: &Path) -> std::io::Result<()> {
        fs::rename(from, to)
    }

    fn remove_dir_all(&mut self, path: &Path) -> std::io::Result<()> {
        fs::remove_dir_all(path)
    }
}

pub(crate) fn install(request: InstallRequest) -> Result<InstallOutcome> {
    install_with_ops(request, &mut StdFileOperations)
}

fn install_with_ops<O: FileOperations>(
    request: InstallRequest,
    ops: &mut O,
) -> Result<InstallOutcome> {
    let InstallRequest { agent, scope, home } = request;
    let destinations = destinations_for(agent, &scope, home.as_deref())?;
    let root = selected_root(&scope, home.as_deref())?;
    let skills = embedded::skill_names();

    for destination in &destinations {
        preflight_destination(root, &destination.path, &skills)?;
    }
    let mut warnings = Vec::new();
    for destination in &destinations {
        ensure_destination(root, &destination.path, ops)?;
        #[cfg(windows)]
        ops.require_persistent_acls(&destination.path)
            .map_err(|error| io_error("check destination ACL support", &destination.path, error))?;
        #[cfg(target_os = "macos")]
        if let Some(warning) = check_macos_staging_permissions(&destination.path) {
            warnings.push(warning);
        }
    }

    let mut locks = acquire_all_locks(&destinations, ops)?;
    if let Err(error) = authoritative_preflight(root, &destinations, &skills) {
        return Err(release_after_error(error, &mut locks, ops));
    }

    let mut installed_pairs = Vec::new();
    let mut installed_destinations = Vec::new();
    for destination in &destinations {
        let mut installed = Vec::new();
        for skill in &skills {
            if let Err(error) = transaction::install_skill(destination, skill, ops, &mut warnings) {
                let error = warnings
                    .iter()
                    .fold(error, |error, warning| append_detail(error, warning));
                let error = append_installed(error, &installed_pairs);
                return Err(release_after_error(error, &mut locks, ops));
            }
            installed.push((*skill).to_string());
            installed_pairs.push(((*skill).to_string(), destination.path.clone()));
        }
        installed_destinations.push(InstalledDestination {
            layout: destination.layout,
            path: destination.path.clone(),
            installed,
        });
    }

    warnings.extend(release_all_locks(&mut locks, ops));
    Ok(InstallOutcome {
        destinations: installed_destinations,
        warnings,
    })
}

/// Report what [`install`] would do, without a write or a lock (ADR 0263).
pub(crate) fn preview(request: InstallRequest) -> Result<PreviewOutcome> {
    preview_with_ops(request, &mut StdFileOperations)
}

/// Checks run in the order of [`install_with_ops`], so the first error is the install's.
fn preview_with_ops(
    request: InstallRequest,
    ops: &mut impl FileOperations,
) -> Result<PreviewOutcome> {
    let InstallRequest { agent, scope, home } = request;
    let resolved = destinations_for(agent, &scope, home.as_deref())?;
    let root = selected_root(&scope, home.as_deref())?;
    let skills = embedded::skill_names();
    let mut refusal = None;
    let mut warnings = Vec::new();

    let mut destinations: Vec<_> = resolved
        .iter()
        .map(|destination| preview_targets(root, destination, &skills, ops, &mut refusal))
        .collect();
    let existing = |preview: &DestinationPreview| preview.action == PreviewAction::Use;
    for (preview, destination) in destinations.iter_mut().zip(&resolved) {
        if existing(preview) {
            if let Err(error) = preview_permissions(&destination.path, ops, &mut warnings) {
                refuse_destination(preview, error, &mut refusal);
            }
        }
    }
    for (preview, destination) in destinations.iter_mut().zip(&resolved) {
        if existing(preview) {
            match preview_lock(&destination.path) {
                Ok(item) => preview.unverified.extend(item),
                Err(error) => refuse_destination(preview, error, &mut refusal),
            }
        }
        if preview.action != PreviewAction::Refuse {
            preview.unverified.extend(write_checks(preview.action));
        }
    }

    Ok(PreviewOutcome {
        destinations,
        warnings,
        refusal: refusal.map(|error| append_detail(error, "dry run: nothing was written")),
    })
}

fn preview_targets(
    root: &Path,
    destination: &ResolvedDestination,
    skills: &[&str],
    ops: &mut impl FileOperations,
    refusal: &mut Option<BzrError>,
) -> DestinationPreview {
    let planned = skills.iter().map(|skill| SkillPreview {
        name: (*skill).to_string(),
        action: PreviewAction::Create,
        reason: None,
    });
    let mut preview = DestinationPreview {
        layout: destination.layout.into(),
        path: destination.path.display().to_string(),
        action: PreviewAction::Create,
        reason: None,
        skills: planned.collect(),
        unverified: Vec::new(),
    };
    if let Err(error) = validate_components(root, &destination.path) {
        refuse_destination(&mut preview, error, refusal);
        return preview;
    }
    if fs::symlink_metadata(&destination.path).is_ok() {
        preview.action = PreviewAction::Use;
    }
    for skill in &mut preview.skills {
        match preflight_target(&destination.path.join(&skill.name), &skill.name, ops) {
            Ok(true) => skill.action = PreviewAction::Replace,
            Ok(false) => {}
            Err(error) => {
                skill.action = PreviewAction::Refuse;
                skill.reason = Some(error.to_string());
                refusal.get_or_insert(error);
            }
        }
    }
    preview
}

/// A skill that already has its own reason keeps it.
fn refuse_destination(
    preview: &mut DestinationPreview,
    error: BzrError,
    refusal: &mut Option<BzrError>,
) {
    let reason = error.to_string();
    refusal.get_or_insert(error);
    preview.action = PreviewAction::Refuse;
    for skill in &mut preview.skills {
        skill.action = PreviewAction::Refuse;
        skill.reason.get_or_insert_with(|| reason.clone());
    }
    preview.reason = Some(reason);
}

#[cfg_attr(
    not(windows),
    expect(clippy::unnecessary_wraps, reason = "only the Windows check can fail")
)]
fn preview_permissions(
    destination: &Path,
    ops: &mut impl FileOperations,
    warnings: &mut Vec<String>,
) -> Result<()> {
    #[cfg(windows)]
    ops.require_persistent_acls(destination)
        .map_err(|error| io_error("check destination ACL support", destination, error))?;
    #[cfg(target_os = "macos")]
    warnings.extend(check_macos_staging_permissions(destination));
    let _ = (destination, ops, warnings);
    Ok(())
}

/// Only taking the lock tells a held one from a stale one, so a valid layout stays undecided.
fn preview_lock(destination: &Path) -> Result<Option<UnverifiedItem>> {
    let lock_path = destination.join(LOCK_DIRECTORY);
    if matches!(fs::symlink_metadata(&lock_path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound)
    {
        return Ok(None);
    }
    inspect_existing_lock(&lock_path)?;
    Ok(Some(UnverifiedItem {
        check: UnverifiedCheck::Lock,
        detail: format!(
            "an install lock exists at '{}'; it may be held by a running install, be stale, \
             or have an unusable PID file",
            lock_path.display()
        ),
    }))
}

fn write_checks(action: PreviewAction) -> impl Iterator<Item = UnverifiedItem> {
    let staging = cfg!(target_os = "linux") || action == PreviewAction::Create;
    let write_access = UnverifiedItem {
        check: UnverifiedCheck::WriteAccess,
        detail: "only a write shows whether the destination is writable".into(),
    };
    let staging = staging.then(|| UnverifiedItem {
        check: UnverifiedCheck::StagingPermissions,
        detail: "only an install shows the owner, permissions and ACL support of its staging \
                 directory"
            .into(),
    });
    std::iter::once(write_access).chain(staging)
}

pub(crate) fn selected_root<'a>(
    scope: &'a InstallScope,
    home: Option<&'a Path>,
) -> Result<&'a Path> {
    match scope {
        InstallScope::Global => home.ok_or_else(|| {
            BzrError::input(
                "could not resolve a home directory for global skill installation".into(),
            )
        }),
        InstallScope::Project(project) => Ok(project),
    }
}

pub(crate) fn destinations_for(
    agent: AgentTarget,
    scope: &InstallScope,
    home: Option<&Path>,
) -> Result<Vec<ResolvedDestination>> {
    let root = selected_root(scope, home)?;
    let mut destinations = Vec::new();
    match agent {
        AgentTarget::Standard | AgentTarget::Bob | AgentTarget::Codex => {
            destinations.push(ResolvedDestination {
                layout: "agents",
                path: root.join(".agents/skills"),
            });
        }
        AgentTarget::Claude => destinations.push(ResolvedDestination {
            layout: "claude",
            path: root.join(".claude/skills"),
        }),
        AgentTarget::All => {
            destinations.push(ResolvedDestination {
                layout: "agents",
                path: root.join(".agents/skills"),
            });
            destinations.push(ResolvedDestination {
                layout: "claude",
                path: root.join(".claude/skills"),
            });
        }
    }
    Ok(destinations)
}

fn preflight_destination(root: &Path, destination: &Path, skills: &[&str]) -> Result<()> {
    validate_components(root, destination)?;
    for skill in skills {
        preflight_target(&destination.join(skill), skill, &mut StdFileOperations)?;
    }
    Ok(())
}

/// True when the install would replace a managed copy, false when it would create one.
fn preflight_target(target: &Path, skill: &str, ops: &mut impl FileOperations) -> Result<bool> {
    let managed = inspect_target(target, skill, ops)?;
    if managed {
        require_mount_free(target, ops)?;
    }
    Ok(managed)
}

/// Why `path` cannot be removed as one mount, or `None` when it can (ADR 0149).
fn mount_boundary_reason(path: &Path, ops: &mut impl FileOperations) -> Option<String> {
    match ops.mount_boundary(path) {
        Ok(None) => None,
        Ok(Some(boundary)) => Some(format!("'{}' is on another mount", boundary.display())),
        Err(error) => Some(format!("cannot inspect mounts: {error}")),
    }
}

/// Refuse to detach a managed target whose tree reaches another mount.
fn require_mount_free(target: &Path, ops: &mut impl FileOperations) -> Result<()> {
    match mount_boundary_reason(target, ops) {
        None => Ok(()),
        Some(reason) => Err(BzrError::DataIntegrity(format!(
            "refusing skill target '{}': cannot establish mount-free ownership: {reason}",
            target.display()
        ))),
    }
}

fn authoritative_preflight(
    root: &Path,
    destinations: &[ResolvedDestination],
    skills: &[&str],
) -> Result<()> {
    for destination in destinations {
        preflight_destination(root, &destination.path, skills)?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn check_macos_staging_permissions(destination: &Path) -> Option<String> {
    let output = std::process::Command::new("/usr/bin/osascript")
        .args([
            "-l",
            "JavaScript",
            "-e",
            include_str!("macos_staging.js"),
            "--",
        ])
        .arg(destination)
        .output();
    macos_staging_warning(destination, output)
}

#[cfg(target_os = "macos")]
fn macos_staging_warning(
    destination: &Path,
    output: std::io::Result<std::process::Output>,
) -> Option<String> {
    if output.is_ok_and(|output| output.status.success()) {
        return None;
    }
    Some(format!(
        "warning: other principals can modify skills installed at '{}'; \
         destination permissions are shared or could not be verified",
        destination.display()
    ))
}

fn validate_components(root: &Path, destination: &Path) -> Result<()> {
    let relative = destination.strip_prefix(root).map_err(|_| {
        BzrError::DataIntegrity(format!(
            "skill destination '{}' escapes selected root '{}'",
            destination.display(),
            root.display()
        ))
    })?;
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(component) = component else {
            return Err(BzrError::DataIntegrity(format!(
                "skill destination is not normalized: '{}'",
                destination.display()
            )));
        };
        current.push(component);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if is_link(&metadata) => {
                return Err(BzrError::DataIntegrity(format!(
                    "refusing skill destination '{}': component '{}' is a symbolic link \
                     or reparse point",
                    destination.display(),
                    current.display()
                )));
            }
            Ok(metadata) if !metadata.is_dir() => {
                return Err(BzrError::DataIntegrity(format!(
                    "refusing skill destination '{}': component '{}' is not a directory",
                    destination.display(),
                    current.display()
                )));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(io_error("inspect destination component", &current, error)),
        }
    }
    Ok(())
}

fn ensure_destination<O: FileOperations>(
    root: &Path,
    destination: &Path,
    ops: &mut O,
) -> Result<()> {
    let relative = destination.strip_prefix(root).map_err(|_| {
        BzrError::DataIntegrity(format!(
            "destination escaped root: '{}'",
            destination.display()
        ))
    })?;
    let mut current = root.to_path_buf();
    for component in relative.components() {
        let Component::Normal(component) = component else {
            return Err(BzrError::DataIntegrity(format!(
                "destination is not normalized: '{}'",
                destination.display()
            )));
        };
        current.push(component);
        match fs::symlink_metadata(&current) {
            Ok(metadata) if is_link(&metadata) || !metadata.is_dir() => {
                return Err(BzrError::DataIntegrity(format!(
                    "refusing destination component changed during creation: '{}'",
                    current.display()
                )));
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                match ops.create_dir(&current) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                        validate_concurrently_created_directory(&current)?;
                    }
                    Err(error) => {
                        return Err(io_error("create destination directory", &current, error));
                    }
                }
            }
            Err(error) => return Err(io_error("inspect destination component", &current, error)),
        }
    }
    Ok(())
}

fn validate_concurrently_created_directory(path: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| io_error("inspect concurrently created directory", path, error))?;
    if is_link(&metadata) {
        return Err(BzrError::DataIntegrity(format!(
            "refusing concurrently created destination '{}': symbolic link or reparse point",
            path.display()
        )));
    }
    if !metadata.is_dir() {
        return Err(BzrError::DataIntegrity(format!(
            "refusing concurrently created destination '{}': path is not a directory",
            path.display()
        )));
    }
    Ok(())
}

// Windows directory junctions and other reparse points need not be symbolic links.
fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn entry_metadata(
    path: &Path,
    ops: &mut impl FileOperations,
) -> std::io::Result<Option<fs::Metadata>> {
    match ops.symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// True for a managed directory, false for a genuinely absent target.
fn inspect_target(target: &Path, skill: &str, ops: &mut impl FileOperations) -> Result<bool> {
    let Some(metadata) = entry_metadata(target, ops)
        .map_err(|error| io_error("inspect skill target", target, error))?
    else {
        return Ok(false);
    };
    if is_link(&metadata) {
        return Err(BzrError::DataIntegrity(format!(
            "refusing skill target '{}': target is a symbolic link or reparse point",
            target.display()
        )));
    }
    if !metadata.is_dir() {
        return Err(BzrError::DataIntegrity(format!(
            "refusing foreign skill target '{}': target is not a directory",
            target.display()
        )));
    }
    if !has_valid_sentinel(target, skill, ops)? {
        return Err(BzrError::DataIntegrity(format!(
            "refusing foreign skill target '{}': ownership sentinel is invalid",
            target.display()
        )));
    }
    Ok(true)
}

fn has_valid_sentinel(target: &Path, skill: &str, ops: &mut impl FileOperations) -> Result<bool> {
    let path = target.join(SENTINEL);
    let Some(metadata) = entry_metadata(&path, ops)
        .map_err(|error| io_error("inspect ownership sentinel", &path, error))?
    else {
        return Ok(false);
    };
    if is_link(&metadata) || !metadata.is_file() || metadata.len() > SENTINEL_MAX_BYTES as u64 {
        return Ok(false);
    }
    let file =
        File::open(&path).map_err(|error| io_error("open ownership sentinel", &path, error))?;
    let mut bytes = Vec::with_capacity(SENTINEL_MAX_BYTES + 1);
    file.take((SENTINEL_MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| io_error("read ownership sentinel", &path, error))?;
    Ok(bytes.len() <= SENTINEL_MAX_BYTES && parse_sentinel(&bytes, skill))
}

pub(crate) fn parse_sentinel(bytes: &[u8], skill: &str) -> bool {
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let mut fields = BTreeMap::new();
    let mut lines = text.split('\n').peekable();
    while let Some(line) = lines.next() {
        if !parse_sentinel_line(line, lines.peek().is_some(), &mut fields) {
            return false;
        }
    }
    required_sentinel_fields_are_valid(&fields, skill)
}

fn parse_sentinel_line<'a>(
    raw: &'a str,
    has_following_line: bool,
    fields: &mut BTreeMap<&'a str, &'a str>,
) -> bool {
    if raw.is_empty() {
        return !has_following_line;
    }
    let Some(line) = normalize_sentinel_line(raw, has_following_line) else {
        return false;
    };
    let Some((key, value)) = line.split_once(": ") else {
        return false;
    };
    if key.is_empty() || key.contains(':') || value.is_empty() {
        return false;
    }
    fields.insert(key, value).is_none()
}

fn normalize_sentinel_line(raw: &str, has_following_line: bool) -> Option<&str> {
    if raw.contains('\r') {
        return raw.strip_suffix('\r').filter(|_| has_following_line);
    }
    Some(raw)
}

fn required_sentinel_fields_are_valid(fields: &BTreeMap<&str, &str>, skill: &str) -> bool {
    let required = [
        "managed-by",
        "installed-skill",
        "source-version",
        "source-commit",
    ];
    required
        .iter()
        .all(|key| required_sentinel_value_is_valid(fields, key))
        && fields.get("managed-by") == Some(&"bzr-skill")
        && fields.get("installed-skill") == Some(&skill)
}

fn required_sentinel_value_is_valid(fields: &BTreeMap<&str, &str>, key: &str) -> bool {
    fields
        .get(key)
        .is_some_and(|value| value.is_ascii() && !value.is_empty())
}

struct DestinationLock {
    path: PathBuf,
    pid_file: Option<File>,
}

impl DestinationLock {
    #[cfg(test)]
    fn path(&self) -> &Path {
        &self.path
    }

    fn release<O: FileOperations>(&mut self, ops: &mut O) -> std::io::Result<()> {
        let Some(file) = self.pid_file.take() else {
            return Ok(());
        };
        let detached = detach_destination_lock(&self.path, &file);
        close_pid(file);
        self.path = detached?;
        ops.remove_dir_all(&self.path)
    }
}

impl Drop for DestinationLock {
    fn drop(&mut self) {
        let _ = self.release(&mut StdFileOperations);
    }
}

fn close_pid(file: File) {
    // A forked child can hold a duplicate until exec.
    #[cfg(unix)]
    if let Err(error) = file.unlock() {
        tracing::warn!(%error, "failed to unlock installer PID file before close");
    }
    drop(file);
}

fn detach_stale_lock(lock: &Path, pid: &Path, file: &File) -> Result<PathBuf> {
    validate_locked_pid(file, pid, lock)?;
    validate_stale_lock_entries(lock)?;
    detach_destination_lock(lock, file)
        .map_err(|error| io_error("detach stale destination lock", lock, error))
}

fn detach_destination_lock(path: &Path, file: &File) -> std::io::Result<PathBuf> {
    let cleanup = lock_cleanup_path(path)?;
    #[cfg(windows)]
    windows_lock::detach(path, file, &cleanup)?;
    #[cfg(not(windows))]
    {
        #[cfg(unix)]
        verify_lock_owner(path, file)?;
        #[cfg(not(unix))]
        let _ = file;
        fs::rename(path, &cleanup)?;
    }
    Ok(cleanup)
}

fn lock_cleanup_path(lock_path: &Path) -> std::io::Result<PathBuf> {
    let parent = lock_path.parent().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("destination lock has no parent: '{}'", lock_path.display()),
        )
    })?;
    Ok(temporary_path(parent, "lock", "release"))
}

fn acquire_destination_lock(destination: &Path) -> Result<DestinationLock> {
    let lock_path = destination.join(LOCK_DIRECTORY);
    match fs::create_dir(&lock_path) {
        Ok(()) => create_lock_file(lock_path),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            recover_or_refuse_existing_lock(&lock_path)?;
            fs::create_dir(&lock_path)
                .map_err(|error| io_error("acquire destination lock", &lock_path, error))?;
            create_lock_file(lock_path)
        }
        Err(error) => Err(io_error("acquire destination lock", &lock_path, error)),
    }
}

#[cfg(unix)]
fn verify_lock_owner(path: &Path, file: &File) -> std::io::Result<()> {
    use std::os::unix::fs::MetadataExt as _;

    // The original owner may have released this name between open and lock.
    if !fs::symlink_metadata(path)?.is_dir() {
        return Err(std::io::Error::other("lock directory changed"));
    }
    let marker = fs::symlink_metadata(path.join("pid"))?;
    let held = file.metadata()?;
    if !marker.is_file() || (marker.dev(), marker.ino()) != (held.dev(), held.ino()) {
        return Err(std::io::Error::other("lock PID file changed"));
    }
    Ok(())
}

fn create_lock_file(lock_path: PathBuf) -> Result<DestinationLock> {
    let pid_path = lock_path.join("pid");
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&pid_path)
        .map_err(|error| {
            let failure = io_error("publish destination lock", &pid_path, error);
            #[cfg(unix)]
            if let Err(error) = fs::remove_dir(&lock_path) {
                return append_detail(
                    failure,
                    &format!("lock cleanup failed at '{}': {error}", lock_path.display()),
                );
            }
            #[cfg(not(unix))]
            let _ = fs::remove_dir_all(&lock_path);
            failure
        })?;
    let published = file
        .lock()
        .and_then(|()| writeln!(file, "{}", std::process::id()))
        .and_then(|()| file.sync_data());
    let lock = DestinationLock {
        path: lock_path,
        pid_file: Some(file),
    };
    match published {
        Ok(()) => Ok(lock),
        Err(error) => Err(publication_error(lock, error, &mut StdFileOperations)),
    }
}

fn publication_error(
    mut lock: DestinationLock,
    error: std::io::Error,
    ops: &mut impl FileOperations,
) -> BzrError {
    let failure = io_error("publish destination lock", &lock.path.join("pid"), error);
    // A failed sync can leave a valid marker. Keep recovery excluded until detach.
    #[cfg(unix)]
    if let Err(error) = lock.release(ops) {
        return append_detail(
            failure,
            &format!("lock cleanup failed at '{}': {error}", lock.path.display()),
        );
    }
    #[cfg(not(unix))]
    {
        drop(lock.pid_file.take());
        let _ = ops.remove_dir_all(&lock.path);
    }
    failure
}

fn recover_or_refuse_existing_lock(lock_path: &Path) -> Result<()> {
    let pid_path = inspect_existing_lock(lock_path)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&pid_path)
        .map_err(|error| pid_open_error(lock_path, &pid_path, error))?;
    recover_open_lock(lock_path, &pid_path, file)
}

/// Check what can be known without opening the PID file, and return its path.
fn inspect_existing_lock(lock_path: &Path) -> Result<PathBuf> {
    let lock_metadata = fs::symlink_metadata(lock_path)
        .map_err(|error| io_error("inspect destination lock", lock_path, error))?;
    if lock_metadata.file_type().is_symlink() || !lock_metadata.is_dir() {
        return Err(BzrError::DataIntegrity(format!(
            "refusing destination lock '{}': lock path is a symbolic link or not a directory",
            lock_path.display()
        )));
    }
    validate_stale_lock_entries(lock_path)?;
    let pid_path = lock_path.join("pid");
    let pid_metadata = fs::symlink_metadata(&pid_path)
        .map_err(|error| unreadable_pid(lock_path, &pid_path, &error))?;
    if pid_metadata.file_type().is_symlink() || !pid_metadata.is_file() {
        return Err(BzrError::DataIntegrity(format!(
            concat!(
                "refusing destination lock '{}': PID file '{}' is a symbolic link ",
                "or not a regular file"
            ),
            lock_path.display(),
            pid_path.display()
        )));
    }
    if pid_metadata.len() > PID_MARKER_MAX_BYTES as u64 {
        return Err(BzrError::DataIntegrity(format!(
            "destination lock '{}' PID marker exceeds the maximum of {} bytes",
            lock_path.display(),
            PID_MARKER_MAX_BYTES
        )));
    }
    Ok(pid_path)
}

fn recover_open_lock(lock_path: &Path, pid_path: &Path, file: File) -> Result<()> {
    match file.try_lock() {
        Err(TryLockError::WouldBlock) => Err(BzrError::DataIntegrity(format!(
            "destination is locked at '{}' by a live bzr process",
            lock_path.display()
        ))),
        Err(TryLockError::Error(error)) => {
            Err(io_error("inspect destination lock", pid_path, error))
        }
        Ok(()) => {
            let detached = detach_stale_lock(lock_path, pid_path, &file);
            close_pid(file);
            let cleanup = detached?;
            validate_stale_lock_entries(&cleanup)?;
            fs::remove_file(cleanup.join("pid"))
                .map_err(|error| io_error("remove stale destination lock PID", &cleanup, error))?;
            fs::remove_dir(&cleanup)
                .map_err(|error| io_error("remove stale destination lock", &cleanup, error))
        }
    }
}

fn pid_open_error(lock_path: &Path, pid_path: &Path, error: std::io::Error) -> BzrError {
    // Probe only to classify the failed open. Recovery uses the read/write handle it locks.
    match File::open(pid_path) {
        Ok(_) => io_error("inspect destination lock", pid_path, error),
        Err(read_error) => unreadable_pid(lock_path, pid_path, &read_error),
    }
}

fn unreadable_pid(lock_path: &Path, pid_path: &Path, error: &std::io::Error) -> BzrError {
    BzrError::DataIntegrity(format!(
        "destination is locked at '{}'; PID file '{}' is missing or unreadable: {error}; \
         remove the lock only after verifying no bzr skills install process is using it",
        lock_path.display(),
        pid_path.display()
    ))
}

fn validate_locked_pid(file: &File, pid_path: &Path, lock_path: &Path) -> Result<()> {
    let bytes = read_pid_bytes(file, pid_path, lock_path)?;
    let pid = std::str::from_utf8(&bytes)
        .ok()
        .map(str::trim_end)
        .filter(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
        .ok_or_else(|| {
            BzrError::DataIntegrity(format!(
                "destination lock '{}' has an empty or malformed PID; remove it only after \
                 verifying no bzr skills install process is using it",
                lock_path.display()
            ))
        })?;
    let _pid: u32 = pid.parse().map_err(|_| {
        BzrError::DataIntegrity(format!(
            "destination lock '{}' has an invalid PID",
            lock_path.display()
        ))
    })?;
    Ok(())
}

fn read_pid_bytes<R: std::io::Read>(
    reader: R,
    pid_path: &Path,
    lock_path: &Path,
) -> Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(PID_MARKER_MAX_BYTES + 1);
    reader
        .take((PID_MARKER_MAX_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| unreadable_pid(lock_path, pid_path, &error))?;
    if bytes.len() > PID_MARKER_MAX_BYTES {
        return Err(BzrError::DataIntegrity(format!(
            "destination lock PID marker '{}' exceeds the maximum of {} bytes",
            pid_path.display(),
            PID_MARKER_MAX_BYTES
        )));
    }
    Ok(bytes)
}

fn validate_stale_lock_entries(lock_path: &Path) -> Result<()> {
    let entries = fs::read_dir(lock_path)
        .map_err(|error| io_error("inspect destination lock entries", lock_path, error))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| io_error("inspect destination lock entry", lock_path, error))?;
        if entry.file_name() != "pid" {
            return Err(BzrError::DataIntegrity(format!(
                "destination lock '{}' has unexpected entry '{}'; preserve it and remove the lock \
                 only after verifying no bzr skills install process is using it",
                lock_path.display(),
                entry.path().display()
            )));
        }
    }
    Ok(())
}

fn acquire_all_locks<O: FileOperations>(
    destinations: &[ResolvedDestination],
    ops: &mut O,
) -> Result<Vec<DestinationLock>> {
    let mut paths: Vec<_> = destinations.iter().map(|item| &item.path).collect();
    paths.sort();
    let mut locks = Vec::new();
    for path in paths {
        match acquire_destination_lock(path) {
            Ok(lock) => locks.push(lock),
            Err(error) => return Err(release_after_error(error, &mut locks, ops)),
        }
    }
    Ok(locks)
}

fn write_staged_skill<O: FileOperations>(stage: &Path, skill: &str, ops: &mut O) -> Result<()> {
    for file in embedded::files() {
        let Some(relative) = file.relative_path.strip_prefix(skill) else {
            continue;
        };
        let Some(relative) = relative.strip_prefix('/') else {
            continue;
        };
        let path = stage.join(relative);
        if let Some(parent) = path.parent() {
            ensure_stage_parent(stage, parent)?;
        }
        ops.write_new(&path, file.bytes)
            .map_err(|error| io_error("write staged skill file", &path, error))?;
    }
    let sentinel_path = stage.join(SENTINEL);
    let contents = format!(
        "managed-by: bzr-skill\ninstalled-skill: {skill}\nsource-version: {}\nsource-commit: {}\n",
        env!("CARGO_PKG_VERSION"),
        env!("BZR_GIT_SHA")
    );
    ops.write_new(&sentinel_path, contents.as_bytes())
        .map_err(|error| io_error("write ownership sentinel", &sentinel_path, error))?;
    let entrypoint = stage.join("SKILL.md");
    let metadata = fs::symlink_metadata(&entrypoint)
        .map_err(|error| io_error("verify staged SKILL.md", &entrypoint, error))?;
    if is_link(&metadata) || !metadata.is_file() {
        return Err(BzrError::DataIntegrity(format!(
            "staged skill is missing a regular SKILL.md: '{}'",
            entrypoint.display()
        )));
    }
    Ok(())
}

fn ensure_stage_parent(stage: &Path, parent: &Path) -> Result<()> {
    let relative = parent.strip_prefix(stage).map_err(|_| {
        BzrError::DataIntegrity(format!("staged path escaped stage: '{}'", parent.display()))
    })?;
    let mut current = stage.to_path_buf();
    for component in relative.components() {
        let Component::Normal(component) = component else {
            return Err(BzrError::DataIntegrity(format!(
                "embedded path is not normalized: '{}'",
                relative.display()
            )));
        };
        current.push(component);
        match fs::create_dir(&current) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let metadata = fs::symlink_metadata(&current)
                    .map_err(|error| io_error("inspect staged directory", &current, error))?;
                if is_link(&metadata) || !metadata.is_dir() {
                    return Err(BzrError::DataIntegrity(format!(
                        "staged path is not a directory: '{}'",
                        current.display()
                    )));
                }
            }
            Err(error) => return Err(io_error("create staged directory", &current, error)),
        }
    }
    Ok(())
}

fn temporary_path(parent: &Path, kind: &str, skill: &str) -> PathBuf {
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let token = std::collections::hash_map::RandomState::new().hash_one((
        std::process::id(),
        sequence,
        std::time::SystemTime::now(),
    ));
    parent.join(format!(
        ".bzr-skill.{kind}.{skill}.{}.{token:016x}",
        std::process::id(),
    ))
}

fn release_all_locks<O: FileOperations>(locks: &mut [DestinationLock], ops: &mut O) -> Vec<String> {
    let mut warnings = Vec::new();
    for lock in locks.iter_mut().rev() {
        if let Err(error) = lock.release(ops) {
            let path = lock.path.clone();
            warnings.push(format!(
                "installation completed but could not release lock '{}': {error}; verify no bzr \
                 skills install process is using it before removing it",
                path.display()
            ));
        }
    }
    warnings.sort();
    warnings
}

fn release_after_error<O: FileOperations>(
    mut error: BzrError,
    locks: &mut [DestinationLock],
    ops: &mut O,
) -> BzrError {
    for warning in release_all_locks(locks, ops) {
        error = append_detail(error, &warning);
    }
    error
}

fn append_installed(error: BzrError, installed: &[(String, PathBuf)]) -> BzrError {
    let mut pairs = installed.to_vec();
    pairs.sort();
    let detail = if pairs.is_empty() {
        "installed before failure: none".to_string()
    } else {
        let pairs = pairs
            .iter()
            .map(|(skill, destination)| format!("{skill} -> {}", destination.display()))
            .collect::<Vec<_>>()
            .join(", ");
        format!("installed before failure: {pairs}")
    };
    append_detail(error, &detail)
}

fn append_detail(error: BzrError, detail: &str) -> BzrError {
    match error {
        BzrError::Io(error) => BzrError::Io(std::io::Error::new(
            error.kind(),
            format!("{error}; {detail}"),
        )),
        BzrError::DataIntegrity(message) => BzrError::DataIntegrity(format!("{message}; {detail}")),
        BzrError::InputValidation {
            message,
            field,
            value,
        } => BzrError::InputValidation {
            message: format!("{message}; {detail}"),
            field,
            value,
        },
        other => BzrError::DataIntegrity(format!("{other}; {detail}")),
    }
}

fn io_error(operation: &str, path: &Path, error: std::io::Error) -> BzrError {
    let kind = error.kind();
    let message = error.to_string();
    drop(error);
    BzrError::Io(std::io::Error::new(
        kind,
        format!("{operation} '{}': {message}", path.display()),
    ))
}

#[cfg(feature = "test-helpers")]
pub(crate) fn hold_destination_lock(
    path: &Path,
    ready: &Path,
    release: &Path,
    timeout: std::time::Duration,
) -> Result<()> {
    let _guard = acquire_destination_lock(path)?;
    let ready_stage = ready.with_extension(format!("tmp.{}", std::process::id()));
    fs::write(&ready_stage, b"ready\n")
        .map_err(|error| io_error("write lock-helper readiness", &ready_stage, error))?;
    fs::rename(&ready_stage, ready)
        .map_err(|error| io_error("publish lock-helper readiness", ready, error))?;
    let step = std::time::Duration::from_millis(10);
    let mut remaining = timeout;
    while !release.exists() {
        if remaining.is_zero() {
            return Err(BzrError::Io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!(
                    "timed out waiting for lock-helper release '{}'",
                    release.display()
                ),
            )));
        }
        std::thread::sleep(step);
        remaining = remaining.saturating_sub(step);
    }
    Ok(())
}

#[cfg(test)]
#[path = "installer_tests.rs"]
mod tests;
