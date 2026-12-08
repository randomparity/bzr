//! Native operations for replacing one embedded skill. The caller holds the destination lock.

use std::fs;
use std::path::{Path, PathBuf};

use super::replacement::{next, Outcome, State};
use super::{
    append_detail, entry_metadata, inspect_target, io_error, mount_boundary_reason,
    require_mount_free, temporary_path, write_staged_skill, FileOperations, ResolvedDestination,
};
use crate::error::{BzrError, Result};

pub(super) fn install_skill(
    destination: &ResolvedDestination,
    skill: &str,
    ops: &mut impl FileOperations,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let workspace = temporary_path(&destination.path, "work", skill);
    reserve_workspace(&workspace)?;
    let mut transaction = Transaction {
        target: destination.path.join(skill),
        stage: workspace.join("stage"),
        aside: workspace.join("aside"),
        workspace,
        skill,
        cause: None,
        restored_detail: "restored previous content",
    };
    if let Err(error) = fs::create_dir(&transaction.stage) {
        let error = io_error("create skill stage", &transaction.stage, error);
        return Err(with_cleanup_error(error, transaction.remove_workspace()));
    }
    if let Err(error) = write_staged_skill(&transaction.stage, skill, ops) {
        return Err(with_cleanup_error(error, transaction.clean_stage(ops)));
    }
    transaction.run(ops, warnings)
}

pub(super) fn reserve_workspace(workspace: &Path) -> Result<()> {
    #[cfg(windows)]
    let reservation = super::windows_workspace::create(workspace);
    #[cfg(unix)]
    let reservation = {
        use std::os::unix::fs::DirBuilderExt as _;
        fs::DirBuilder::new().mode(0o700).create(workspace)
    };
    #[cfg(not(any(unix, windows)))]
    let reservation = fs::create_dir(workspace);
    reservation.map_err(|error| io_error("reserve private skill workspace", workspace, error))?;
    #[cfg(target_os = "linux")]
    verify_linux_reservation(workspace, rustix::process::geteuid().as_raw())?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub(super) fn verify_linux_reservation(workspace: &Path, owner: u32) -> Result<()> {
    use rustix::fs::Mode;
    use std::os::unix::fs::MetadataExt as _;

    let non_owner = Mode::RWXG | Mode::RWXO;
    let reason = match fs::symlink_metadata(workspace) {
        Ok(meta)
            if meta.is_dir()
                && meta.uid() == owner
                && !Mode::from_raw_mode(meta.mode()).intersects(non_owner) =>
        {
            return Ok(());
        }
        Ok(_) => "unexpected directory owner, mode, or file type".to_owned(),
        Err(error) => error.to_string(),
    };
    let error = BzrError::DataIntegrity(format!(
        "cannot verify private reservation '{}': {reason}; select a destination supporting private user-owned directories",
        workspace.display()
    ));
    let cleanup = fs::remove_dir(workspace)
        .map_err(|cause| io_error("remove empty skill reservation", workspace, cause));
    Err(with_cleanup_error(error, cleanup))
}

// Keep secondary diagnostics in the original installer's message format and retain
// the initiating error's exit code.
fn detail(error: &BzrError) -> String {
    match error {
        BzrError::Io(error) => error.to_string(),
        BzrError::DataIntegrity(message) => message.clone(),
        other => other.to_string(),
    }
}

fn with_cleanup_error(error: BzrError, cleanup: Result<()>) -> BzrError {
    match cleanup {
        Ok(()) => error,
        Err(cleanup) => append_detail(error, &detail(&cleanup)),
    }
}

struct Transaction<'a> {
    workspace: PathBuf,
    target: PathBuf,
    stage: PathBuf,
    aside: PathBuf,
    skill: &'a str,
    cause: Option<BzrError>,
    restored_detail: &'static str,
}

enum OperationError {
    Failed(BzrError),
    Unknown(BzrError),
}

type Operation = std::result::Result<Outcome, OperationError>;

impl Transaction<'_> {
    fn run(&mut self, ops: &mut impl FileOperations, warnings: &mut Vec<String>) -> Result<()> {
        let mut state = State::Inspect;
        loop {
            let operation = match state {
                State::Inspect => self.inspect(ops),
                State::Detach => {
                    move_entry("move existing skill aside", &self.target, &self.aside, ops)
                }
                State::Recheck => self.recheck(ops),
                State::ActivateNew | State::ActivateExisting => {
                    move_entry("activate staged skill", &self.stage, &self.target, ops)
                }
                State::InheritNew | State::InheritOld => {
                    if let Err(error) = ops.apply_destination_permissions(&self.target) {
                        warnings.push(format!(
                            "apply destination permissions to '{}': {error}",
                            self.target.display()
                        ));
                        Ok(Outcome::Failed)
                    } else {
                        Ok(Outcome::Ok)
                    }
                }
                State::Restore => self.restore(ops),
                State::CleanStage => self
                    .clean_stage(ops)
                    .map(|()| Outcome::Ok)
                    .map_err(OperationError::Failed),
                State::DiscardAside => self.discard_aside(ops),
                State::Success => {
                    if let Err(error) = self.remove_workspace() {
                        warnings.push(error.to_string());
                    }
                    return Ok(());
                }
                State::Warning => {
                    warnings.push(detail(&self.take_cause()));
                    return Ok(());
                }
                State::Preserve => {
                    let detail = self.observed_paths(ops);
                    return Err(append_detail(self.take_cause(), &detail));
                }
                State::Failure => return Err(self.take_cause()),
            };
            let outcome = match operation {
                Ok(outcome) => outcome,
                Err(error) => self.record(error),
            };
            state = next(state, outcome);
        }
    }

    fn record(&mut self, failure: OperationError) -> Outcome {
        let (outcome, error) = match failure {
            OperationError::Failed(error) => (Outcome::Failed, error),
            OperationError::Unknown(error) => (Outcome::Unknown, error),
        };
        self.cause = Some(match self.cause.take() {
            Some(first) => append_detail(first, &detail(&error)),
            None => error,
        });
        outcome
    }

    fn take_cause(&mut self) -> BzrError {
        self.cause.take().unwrap_or_else(|| {
            BzrError::DataIntegrity(format!(
                "unexpected replacement result for '{}'",
                self.target.display()
            ))
        })
    }

    fn inspect(&self, ops: &mut impl FileOperations) -> Operation {
        ops.before_final_target_check(&self.target)
            .map_err(|error| {
                OperationError::Failed(io_error(
                    "prepare final skill target check",
                    &self.target,
                    error,
                ))
            })?;
        match inspect_target(&self.target, self.skill, ops) {
            Ok(true) => require_mount_free(&self.target, ops)
                .map(|()| Outcome::Ok)
                .map_err(OperationError::Failed),
            Ok(false) => Ok(Outcome::Absent),
            Err(error) => Err(OperationError::Failed(error)),
        }
    }

    fn recheck(&mut self, ops: &mut impl FileOperations) -> Operation {
        match inspect_target(&self.aside, self.skill, ops) {
            Ok(true) => Ok(Outcome::Ok),
            Ok(false) => Err(OperationError::Unknown(BzrError::DataIntegrity(format!(
                "cannot recheck detached skill: '{}' is absent",
                self.aside.display()
            )))),
            Err(error @ BzrError::DataIntegrity(_)) => {
                self.restored_detail = "restored foreign content";
                Err(OperationError::Failed(error))
            }
            Err(error) => Err(OperationError::Unknown(error)),
        }
    }

    fn restore(&mut self, ops: &mut impl FileOperations) -> Operation {
        let outcome = move_entry(
            "restore failed moving detached skill",
            &self.aside,
            &self.target,
            ops,
        )?;
        if let Some(error) = self.cause.take() {
            self.cause = Some(append_detail(error, self.restored_detail));
        }
        Ok(outcome)
    }

    fn clean_stage(&self, ops: &mut impl FileOperations) -> Result<()> {
        ops.remove_dir_all(&self.stage)
            .map_err(|error| io_error("could not remove residual stage", &self.stage, error))?;
        self.remove_workspace()
    }

    fn remove_workspace(&self) -> Result<()> {
        // Only an empty reservation is ours to remove here.
        fs::remove_dir(&self.workspace)
            .map_err(|error| io_error("could not remove skill workspace", &self.workspace, error))
    }

    fn discard_aside(&self, ops: &mut impl FileOperations) -> Operation {
        // The replacement already committed; a backup reaching another mount is kept.
        if let Some(reason) = mount_boundary_reason(&self.aside, ops) {
            return Err(OperationError::Failed(BzrError::DataIntegrity(format!(
                "installed '{}' at '{}'; replacement committed; retained previous skill at \
                 '{}': {reason}; unmount or move it, then remove the directory",
                self.skill,
                self.target.display(),
                self.aside.display()
            ))));
        }
        ops.remove_dir_all(&self.aside).map_err(|error| {
            OperationError::Failed(BzrError::Io(std::io::Error::new(
                error.kind(),
                format!(
                    "installed '{}' at '{}' but could not remove residual aside '{}': {error}; \
                 verify the installed target, then remove the aside",
                    self.skill,
                    self.target.display(),
                    self.aside.display()
                ),
            )))
        })?;
        Ok(Outcome::Ok)
    }

    fn observed_paths(&self, ops: &mut impl FileOperations) -> String {
        let mut observations = Vec::new();
        for (name, path) in [
            ("target", &self.target),
            ("stage", &self.stage),
            ("aside", &self.aside),
        ] {
            let observed = describe_entry(&entry_metadata(path, ops));
            observations.push(format!("{name} '{}' ({observed})", path.display()));
        }
        format!("workspace preserved; inspect {}", observations.join(", "))
    }
}

fn describe_entry(entry: &std::io::Result<Option<fs::Metadata>>) -> String {
    match entry {
        Ok(Some(_)) => "present".into(),
        Ok(None) => "absent".into(),
        Err(error) => format!("uninspectable: {error}"),
    }
}

// A single writer operates on exact, vacant destination names. A rename error alone
// cannot establish whether the operation took effect (for example on a network volume).
fn move_entry(operation: &str, from: &Path, to: &Path, ops: &mut impl FileOperations) -> Operation {
    let inspect = |path, error| OperationError::Unknown(io_error(operation, path, error));
    if entry_metadata(from, ops)
        .map_err(|error| inspect(from, error))?
        .is_none()
    {
        return Err(OperationError::Unknown(BzrError::DataIntegrity(format!(
            "{operation}: source '{}' is absent",
            from.display()
        ))));
    }
    if entry_metadata(to, ops)
        .map_err(|error| inspect(to, error))?
        .is_some()
    {
        return Err(OperationError::Failed(BzrError::DataIntegrity(format!(
            "{operation}: destination '{}' is occupied",
            to.display()
        ))));
    }
    if let Err(error) = ops.rename(from, to) {
        let cause = BzrError::Io(std::io::Error::new(
            error.kind(),
            format!(
                "{operation} '{}' to '{}': {error}",
                from.display(),
                to.display()
            ),
        ));
        let source = entry_metadata(from, ops);
        let destination = entry_metadata(to, ops);
        if let (Ok(Some(_)), Ok(None)) = (&source, &destination) {
            return Err(OperationError::Failed(cause));
        }
        let detail = format!(
            "indeterminate rename result (source {}, destination {})",
            describe_entry(&source),
            describe_entry(&destination)
        );
        return Err(OperationError::Unknown(append_detail(cause, &detail)));
    }
    Ok(Outcome::Ok)
}
