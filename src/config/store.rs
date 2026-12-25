use std::cell::Cell;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt as _;

use crate::error::{io_with_context, BzrError, Result};
#[cfg(unix)]
use crate::output::escape_terminal_controls;

use super::Config;

#[cfg(test)]
use self::tests::TestPersistence as ActivePersistence;
#[cfg(not(test))]
use self::FileSystem as ActivePersistence;

trait PersistenceIo {
    fn write(&self, file: &mut fs::File, content: &str) -> std::io::Result<()> {
        file.write_all(content.as_bytes())
    }

    fn sync(&self, file: &fs::File) -> std::io::Result<()> {
        file.sync_all()
    }

    fn replace(&self, temporary: &Path, path: &Path) -> std::io::Result<()> {
        fs::rename(temporary, path)
    }

    #[cfg(unix)]
    fn sync_parent(&self, directory: &fs::File) -> std::io::Result<()> {
        directory.sync_all()
    }
}

#[derive(Default)]
struct FileSystem {}

impl PersistenceIo for FileSystem {}

/// The caller decides whether the locked mutation needs an atomic write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConfigChange {
    Skip,
    Write,
}

impl ConfigChange {
    /// Accumulate changes across the fields owned by a conditional writer.
    pub(crate) fn set<T: PartialEq>(&mut self, field: &mut T, value: T) {
        if *field != value {
            *field = value;
            *self = Self::Write;
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ConfigValidation {
    Required,
    Unvalidated,
}

impl Config {
    /// Resolve the config path for one invocation.
    ///
    /// Precedence: the explicit invocation path > `BZR_CONFIG` > the default
    /// config directory.
    pub fn path_at(path_override: Option<&Path>) -> Result<PathBuf> {
        if let Some(path) = path_override {
            return Ok(path.to_path_buf());
        }
        Self::path_from_environment()
    }

    fn path_from_environment() -> Result<PathBuf> {
        if let Some(env_path) = std::env::var_os("BZR_CONFIG") {
            if !env_path.is_empty() {
                return Ok(PathBuf::from(env_path));
            }
        }
        Self::standard_path()
    }

    fn standard_path() -> Result<PathBuf> {
        let config_dir = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(dirs::config_dir)
            .ok_or_else(|| BzrError::config("cannot determine config directory"))?;
        Ok(config_dir.join("bzr").join("config.toml"))
    }

    /// Return the path to read again after establishing authority for a command source.
    pub(crate) fn trusted_command_path_at(path_override: Option<&Path>) -> Result<PathBuf> {
        let selected = Self::path_at(path_override)?;
        let standard = Self::standard_path()?;
        if selected == standard {
            return Ok(standard);
        }
        match super::file_identity::same_file(&selected, &standard) {
            Ok(true) => Ok(standard),
            Ok(false) => Err(BzrError::config("api_key_command requires the standard bzr config or an alias of that file; configure the named server there")),
            Err(error) => Err(BzrError::config(format!("cannot verify the standard bzr config for api_key_command: {error}; configure the named server in the standard file"))),
        }
    }

    fn ensure_config_dir_at(path_override: Option<&Path>) -> Result<PathBuf> {
        let path = Self::path_at(path_override)?;
        let parent = path
            .parent()
            .ok_or_else(|| BzrError::config("config path has no parent directory"))?
            .to_path_buf();
        let parent_exists = parent.exists();
        fs::create_dir_all(&parent).map_err(|e| {
            io_with_context(
                format!("create config directory '{}'", parent.display()),
                &e,
            )
        })?;
        if !parent_exists {
            set_private_directory_permissions(&parent)?;
        }
        Ok(parent)
    }

    /// Read and parse the config from disk WITHOUT validating it or warning on
    /// permissions. Maps a missing file to `Config::default()`. Used by
    /// update-locked writes and by `load_at`.
    ///
    /// `pub(crate)` so `config remove-server`/`rename-server` can take an
    /// advisory snapshot (existence, default pointer, keyring ref) even when
    /// some unrelated server has invalid fields.
    pub(crate) fn read_unvalidated_at(path_override: Option<&Path>) -> Result<Config> {
        let path = Self::path_at(path_override)?;
        match fs::read_to_string(&path) {
            Ok(content) => toml::from_str(&content).map_err(|e| {
                BzrError::config(format!(
                    "parse config file '{}': {}",
                    path.display(),
                    describe_parse_error(&content, &e)
                ))
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(io_with_context(
                format!("read config file '{}'", path.display()),
                &e,
            )),
        }
    }

    pub fn load_at(path_override: Option<&Path>) -> Result<Config> {
        // Warn on insecure permissions only on an explicit load (preserves today's
        // behavior); `update_locked_at`'s internal reload uses `read_unvalidated`,
        // so it warns once (from `write_to_disk`) rather than twice.
        let path = Self::path_at(path_override)?;
        if path.exists() {
            Self::warn_on_insecure_permissions(&path);
        }
        let config = Self::read_unvalidated_at(path_override)?;
        config.validate()?;
        Ok(config)
    }

    #[cfg(test)]
    pub(super) fn save_at(&self, path: &Path) -> Result<()> {
        self.validate()?;
        self.write_to_disk_at(Some(path))
    }

    /// Apply `mutator` to the config under an exclusive advisory lock, with a
    /// reload from disk *inside* the lock so concurrent processes editing
    /// disjoint fields do not clobber each other.
    ///
    /// The lock (`config.lock`, sibling of `config.toml`) is held only across
    /// the in-memory mutation and the atomic write — never across interactive
    /// I/O. The closure must therefore be self-contained and non-interactive:
    /// run any prompt, keyring, or network step *before* calling this. Because
    /// the config is reloaded from disk first, the closure must not rely on
    /// unpersisted in-memory state, and should upsert (create-if-absent) any
    /// server it means to create.
    ///
    /// Returns the freshly-applied config so callers can use the post-write
    /// state without a second read.
    ///
    /// Non-reentrant: a `mutator` that itself calls `update_locked` returns an
    /// error rather than self-deadlocking.
    pub fn update_locked_at(
        path_override: Option<&Path>,
        mutator: impl FnOnce(&mut Config) -> Result<()>,
    ) -> Result<Config> {
        Self::update_locked_if_at(path_override, ConfigValidation::Required, |config| {
            mutator(config)?;
            Ok(ConfigChange::Write)
        })
    }

    pub fn update_locked_without_validation_at(
        path_override: Option<&Path>,
        mutator: impl FnOnce(&mut Config) -> Result<()>,
    ) -> Result<Config> {
        Self::update_locked_if_at(path_override, ConfigValidation::Unvalidated, |config| {
            mutator(config)?;
            Ok(ConfigChange::Write)
        })
    }

    pub(crate) fn update_locked_if_at(
        path_override: Option<&Path>,
        validation: ConfigValidation,
        mutator: impl FnOnce(&mut Config) -> Result<ConfigChange>,
    ) -> Result<Config> {
        if LOCK_HELD.with(Cell::get) {
            return Err(BzrError::config(
                "internal error: Config::update_locked_at called re-entrantly \
                 (a mutation closure must not write the config itself)",
            ));
        }

        let dir = Self::ensure_config_dir_at(path_override)?;
        let lock_path = dir.join("config.lock");
        let file = open_lock_file(&lock_path)?;
        acquire_exclusive_lock(&file, &lock_path)?;
        LOCK_HELD.with(|held| held.set(true));
        let _guard = LockGuard { file };

        // Reload WITHOUT validation. `Config::load_at` validates unconditionally;
        // validating the reload would make `update_locked_without_validation`
        // fail before a caller can repair or preserve unrelated invalid config.
        // Validated callers check the post-mutation state even if they skip persistence.
        let mut config = Self::read_unvalidated_at(path_override)?;
        let change = mutator(&mut config)?;
        if let ConfigValidation::Required = validation {
            config.validate()?;
        }
        if change == ConfigChange::Write {
            config.write_to_disk_at(path_override)?;
        }
        Ok(config)
    }

    /// Serialize and write the config to its on-disk path atomically:
    /// a uniquely-named sibling temp is created (`0o600` on Unix), fsync'd,
    /// renamed over the target (atomic replace), and the directory is
    /// fsync'd (unix) so the rename survives a crash. A concurrent reader
    /// therefore always sees either the complete old or complete new file.
    fn write_to_disk_at(&self, path_override: Option<&Path>) -> Result<()> {
        let _dir = Self::ensure_config_dir_at(path_override)?;
        let path = Self::path_at(path_override)?;
        reap_stale_temps(&path);
        let content = toml::to_string_pretty(self).map_err(|e| {
            BzrError::config(format!("serialize config file '{}': {e}", path.display()))
        })?;
        // Check the file mode BEFORE the write: `atomic_write` renames a
        // `0o600` temp over the target, so afterwards the file always looks
        // hardened and a pre-existing world-readable config would be silently
        // fixed with no notice that the credentials in it had been exposed.
        #[cfg(unix)]
        warn_if_path_permissions_too_open(&path, 0o077, "config file");
        atomic_write(&path, &content)?;
        Self::warn_on_insecure_permissions(&path);
        Ok(())
    }

    fn warn_on_insecure_permissions(path: &std::path::Path) {
        #[cfg(not(unix))]
        let _ = path;
        #[cfg(unix)]
        {
            if let Some(parent) = path.parent() {
                warn_if_path_permissions_too_open(parent, 0o077, "config directory");
            }
            if path.exists() {
                warn_if_path_permissions_too_open(path, 0o077, "config file");
            }
        }
    }
}

/// Start of a parser message, and the text shown in its place.
const PARSE_PROBLEMS: [(&str, &str); 7] = [
    (
        "invalid type",
        "a value has the wrong type or is out of range",
    ),
    (
        "invalid value:",
        "a value has the wrong type or is out of range",
    ),
    (
        "wanted string or table",
        "a value has the wrong type or is out of range",
    ),
    (
        "unknown variant",
        "a value is not one of the accepted choices",
    ),
    (
        "missing field",
        "a required setting is missing; each server needs a `url`",
    ),
    ("duplicate key", "a key or table is defined more than once"),
    (
        "invalid pinned auth_method",
        "invalid pinned auth_method; use header or query_param",
    ),
];

/// Describe a parse failure without text from the file or the parser (ADR 0271).
///
/// The file can hold credentials. The parser's `Display` quotes the source line and its
/// `message()` can quote a value, so neither may reach the returned text.
fn describe_parse_error(content: &str, error: &toml::de::Error) -> String {
    let message = error.message();
    let problem = PARSE_PROBLEMS
        .iter()
        .find(|(prefix, _)| message.starts_with(prefix))
        .map_or(
            "not valid in a bzr config; check for a missing quote, bracket or `=`, \
             text without quotes, a backslash in double quotes, or a key used twice",
            |(_, problem)| *problem,
        );
    let Some(span) = error.span() else {
        return problem.to_owned();
    };
    let (line, column) = content
        .char_indices()
        .take_while(|(index, _)| *index < span.start)
        .fold((1, 1), |(line, column), (_, character)| match character {
            '\n' => (line + 1, 1),
            '\r' => (line, column),
            _ => (line, column + 1),
        });
    format!("line {line}, column {column}: {problem}")
}

/// Atomically write `content` to `path`: write a uniquely-named sibling
/// temp file, sync its contents, then rename it over `path`.
/// `rename` replaces the destination atomically on POSIX and on Windows
/// (`MoveFileExW`). The directory is fsync'd on unix so the rename is
/// durable across a crash; on non-unix the concurrent-reader atomicity
/// holds but crash-durability is best-effort.
fn atomic_write(path: &std::path::Path, content: &str) -> Result<()> {
    atomic_write_with_io(path, content, &ActivePersistence::default())
}

fn atomic_write_with_io(path: &Path, content: &str, io: &impl PersistenceIo) -> Result<()> {
    let mut tmp = write_unique_temp_with_io(path, content, io)?;
    io.replace(&tmp.path, path).map_err(|e| {
        io_with_context(
            format!(
                "rename config temp file '{}' to '{}'",
                tmp.path.display(),
                path.display()
            ),
            &e,
        )
    })?;
    tmp.cleanup = false;
    fsync_parent_dir_with_io(path, io)
}

/// Select the test adapter's failure before replacement.
#[cfg(test)]
pub(super) fn set_fail_after_temp(on: bool) {
    tests::set_fail_after_temp(on);
}

thread_local! {
    /// True while this thread holds the config lock inside `update_locked`.
    /// `File::lock` (flock) treats two descriptors in one process as
    /// independent, so a nested `update_locked` would self-deadlock; we
    /// reject re-entry instead.
    static LOCK_HELD: Cell<bool> = const { Cell::new(false) };
}

/// Releases the advisory lock and clears the re-entrancy flag on drop, so an
/// early `?` return or a panic inside the critical section cannot leave the
/// lock held or the flag stuck.
struct LockGuard {
    file: fs::File,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = self.file.unlock();
        LOCK_HELD.with(|held| held.set(false));
    }
}

/// Open (creating if absent) the `config.lock` file `0600`, ready for an
/// advisory lock. The lock file's *contents* are irrelevant — only the
/// kernel lock on the open description matters — so it is never written to.
fn open_lock_file(lock_path: &Path) -> Result<fs::File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        options.mode(0o600);
    }
    options.open(lock_path).map_err(|e| {
        io_with_context(
            format!("open config lock file '{}'", lock_path.display()),
            &e,
        )
    })
}

/// Take the exclusive advisory lock, giving the user feedback if another
/// `bzr` process already holds it. A bare blocking `lock()` would hang the
/// CLI with no output under contention; instead we `try_lock` first and only
/// fall back to blocking after a warn-level tracing event, so the wait is
/// visible on stderr at the default log filter rather than a silent freeze.
/// OS lock failures are I/O errors (ADR 0142).
fn acquire_exclusive_lock(file: &fs::File, lock_path: &Path) -> Result<()> {
    let lock_err = |e: std::io::Error| {
        io_with_context(format!("lock config file '{}'", lock_path.display()), &e)
    };
    match try_lock_config(file) {
        Ok(()) => Ok(()),
        Err(fs::TryLockError::WouldBlock) => {
            tracing::warn!("waiting for another bzr process to finish writing the config…");
            file.lock().map_err(lock_err)
        }
        Err(fs::TryLockError::Error(e)) => Err(lock_err(e)),
    }
}

fn try_lock_config(file: &fs::File) -> std::result::Result<(), fs::TryLockError> {
    #[cfg(test)]
    {
        if tests::fail_temp_io(tests::TempIoFailure::LockBusy).is_err() {
            return Err(fs::TryLockError::WouldBlock);
        }
        tests::fail_temp_io(tests::TempIoFailure::LockError).map_err(fs::TryLockError::Error)?;
    }
    file.try_lock()
}

#[derive(Debug)]
struct ConfigTempPath {
    path: PathBuf,
    cleanup: bool,
}

impl AsRef<Path> for ConfigTempPath {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Drop for ConfigTempPath {
    fn drop(&mut self) {
        if self.cleanup {
            // Preserve the original error; the stale-temp sweep can retry cleanup later.
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Max attempts to find an unused temp name. A collision only happens
/// against a stale same-pid orphan younger than the reaper's age gate, so
/// a few retries with fresh counter values is always enough.
const TEMP_CREATE_ATTEMPTS: u32 = 16;

/// The shared filename prefix for this config's sibling temp files:
/// `<config-file-name>.` (e.g. `config.toml.`). Both the temp **creator**
/// ([`candidate_temp_path`]) and the temp **reaper** ([`reap_stale_temps`])
/// derive their match from this one helper, so the two sides cannot drift:
/// every name the creator can produce is one the reaper will recognize.
fn temp_prefix(path: &std::path::Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    format!("{name}.")
}

/// A candidate sibling temp path: `config.toml.<pid>.<counter>.tmp`. The
/// counter is process-global and monotonic, so each call yields a fresh
/// name; combined with the pid this is unique across concurrent writers.
fn candidate_temp_path(path: &std::path::Path) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let name = format!("{}{pid}.{n}.tmp", temp_prefix(path));
    match path.parent() {
        Some(dir) => dir.join(name),
        None => PathBuf::from(name),
    }
}

/// Return an owned original-spelling sibling after closing its synced file.
#[cfg(test)]
fn write_unique_temp(path: &Path, content: &str) -> Result<ConfigTempPath> {
    write_unique_temp_with_io(path, content, &FileSystem {})
}

fn write_unique_temp_with_io(
    path: &Path,
    content: &str,
    io: &impl PersistenceIo,
) -> Result<ConfigTempPath> {
    for _ in 0..TEMP_CREATE_ATTEMPTS {
        let tmp = candidate_temp_path(path);
        let mut file = match create_new_private(&tmp) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(io_with_context(
                    format!(
                        "create config temp file '{}' for '{}'",
                        tmp.display(),
                        path.display()
                    ),
                    &e,
                ))
            }
        };
        let tmp = ConfigTempPath {
            path: tmp,
            cleanup: true,
        };
        io.write(&mut file, content).map_err(|e| {
            io_with_context(
                format!("write config temp file '{}'", tmp.path.display()),
                &e,
            )
        })?;
        io.sync(&file).map_err(|e| {
            io_with_context(
                format!("fsync config temp file '{}'", tmp.path.display()),
                &e,
            )
        })?;
        return Ok(tmp);
    }
    Err(BzrError::config(format!(
        "could not create a unique config temp file for '{}' after repeated attempts",
        path.display()
    )))
}

fn create_new_private(tmp: &std::path::Path) -> std::io::Result<fs::File> {
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        options.mode(0o600);
    }
    options.open(tmp)
}

#[cfg(all(test, unix))]
pub(super) fn fsync_parent_dir(path: &Path) -> Result<()> {
    fsync_parent_dir_with_io(path, &FileSystem {})
}

#[cfg(unix)]
fn fsync_parent_dir_with_io(path: &Path, io: &impl PersistenceIo) -> Result<()> {
    let Some(dir) = path.parent() else {
        return Ok(());
    };
    let handle = fs::File::open(dir)
        .map_err(|e| after_replacement_error("open config parent directory", dir, path, &e))?;
    io.sync_parent(&handle)
        .map_err(|e| after_replacement_error("fsync config parent directory", dir, path, &e))
}

/// Report a directory-durability failure that follows the rename: `path` already
/// holds the new config, so the caller must check it rather than assume the old
/// one survived (ADR 0142).
#[cfg(unix)]
fn after_replacement_error(
    operation: &str,
    dir: &Path,
    path: &Path,
    error: &std::io::Error,
) -> BzrError {
    BzrError::Io(std::io::Error::new(
        error.kind(),
        format!(
            "{operation} '{}': {error}; '{}' was already replaced, so the new config may \
             already be visible; check it before retrying",
            dir.display(),
            path.display()
        ),
    ))
}

#[cfg(not(unix))]
fn fsync_parent_dir_with_io(_path: &Path, _io: &impl PersistenceIo) -> Result<()> {
    Ok(())
}

/// How old a temp sibling must be before the reaper treats it as a
/// crash orphan. This is a conservative retention window for fresh siblings,
/// rather than a process-liveness check.
const STALE_TEMP_AGE: std::time::Duration = std::time::Duration::from_secs(3600);

/// Remove config-prefixed `.tmp` crash orphans older than [`STALE_TEMP_AGE`].
/// Named owners clean ordinary errors but cannot run after process death. Keep the
/// age gate so fresh siblings are retained; both naming generations use [`temp_prefix`].
fn reap_stale_temps(path: &std::path::Path) {
    let Some(dir) = path.parent() else {
        return;
    };
    let prefix = temp_prefix(path);
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !(name.starts_with(prefix.as_str()) && name.ends_with(".tmp")) {
            continue;
        }
        let is_old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|mtime| mtime.elapsed().ok())
            .is_some_and(|age| age >= STALE_TEMP_AGE);
        if is_old {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(unix)]
fn set_private_directory_permissions(path: &std::path::Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|e| {
        io_with_context(
            format!(
                "set private permissions on config directory '{}'",
                path.display()
            ),
            &e,
        )
    })?;
    Ok(())
}

#[cfg(not(unix))]
fn set_private_directory_permissions(_path: &std::path::Path) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn warn_if_path_permissions_too_open(path: &std::path::Path, mask: u32, kind: &str) {
    use std::os::unix::fs::PermissionsExt;

    let Ok(metadata) = fs::metadata(path) else {
        return;
    };
    let mode = metadata.permissions().mode();
    if mode & mask == 0 {
        return;
    }

    let shown = escape_terminal_controls(&path.display().to_string());
    let mode_fix = if kind == "config directory" {
        "700"
    } else {
        "600"
    };
    tracing::warn!(
        "{kind} '{shown}' has overly broad permissions ({:o}); expected owner-only access. \
         Fix with `chmod {mode_fix}` '{shown}'",
        mode & 0o777,
    );
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
