//! Regenerates manpages into an output directory, reconciling against the
//! `.bzr-manpages-v1` ownership record (ADR 0144, `docs/dev/manpages.md`).
//!
//! Pages are rendered into a private staging directory inside the output
//! directory. Before anything changes, every page about to be written and every
//! recorded page no longer generated is checked without following links; any
//! collision aborts the run untouched. Pages are then renamed into place,
//! proven stale pages removed, and the new record renamed into place last.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fs::{self, DirEntry, Metadata};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, bail, Context, Result};
use tempfile::TempDir;

use crate::manifest::{is_page_name, sha256_hex, Manifest, MANIFEST_NAME};

const STAGE_PREFIX: &str = ".bzr-manpages-stage-";
const ALIAS: &str = "alias: the name resolves to a differently spelled directory entry";
const NOT_REGULAR: &str = "not a regular file";
const MODIFIED: &str = "modified since it was generated";
const RECOVERY_HINT: &str = "the previous .bzr-manpages-v1 is still authoritative; \
     see \"Interrupted runs\" in docs/dev/manpages.md";

/// What one generation run did.
#[derive(Debug, Default)]
pub struct Summary {
    pub written: usize,
    pub unchanged: usize,
    pub removed: usize,
    /// Recorded pages no longer generated that were left in place, with the
    /// reason; their records are retired.
    pub kept: Vec<(String, &'static str)>,
}

/// Page name to SHA-256 hex of the bytes about to be installed.
type Staged = BTreeMap<String, String>;

#[derive(Default)]
struct Plan {
    install: Vec<String>,
    unchanged: usize,
    remove: Vec<String>,
    kept: Vec<(String, &'static str)>,
}

enum Active {
    Install,
    Unchanged,
    Collision(&'static str),
}

enum Stale {
    Retire,
    Remove,
    Keep(&'static str),
}

/// Renders `cmd` and its visible subcommands into `out`, removing pages this
/// generator recorded earlier that are no longer generated.
pub fn generate(cmd: clap::Command, out: &Path) -> Result<Summary> {
    fs::create_dir_all(out)
        .with_context(|| format!("creating manpage output directory {}", out.display()))?;
    let index = index_names(out)?;
    let old = load_manifest(out, &index)?;
    let (stage_dir, staged) = stage(cmd, out)?;
    let plan = preflight(out, &index, &old, &staged)?;
    apply(out, stage_dir.path(), &plan, staged)?;
    let stage_path = stage_dir.path().to_path_buf();
    stage_dir
        .close()
        .with_context(|| format!("removing staging directory {}", stage_path.display()))?;
    Ok(Summary {
        written: plan.install.len(),
        unchanged: plan.unchanged,
        removed: plan.remove.len(),
        kept: plan.kept,
    })
}

/// Literal names of the entries directly inside `out`.
fn index_names(out: &Path) -> Result<BTreeSet<OsString>> {
    let read_err = || format!("listing {}", out.display());
    fs::read_dir(out)
        .with_context(read_err)?
        .map(|entry| Ok(entry.with_context(read_err)?.file_name()))
        .collect()
}

/// `symlink_metadata`, with genuine absence as `None` and any other error fatal.
fn inspect(path: &Path) -> Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err).with_context(|| format!("inspecting {}", path.display())),
    }
}

fn hash_file(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(sha256_hex(&bytes))
}

fn is_indexed(index: &BTreeSet<OsString>, name: &str) -> bool {
    index.contains(OsStr::new(name))
}

fn load_manifest(out: &Path, index: &BTreeSet<OsString>) -> Result<Manifest> {
    let path = out.join(MANIFEST_NAME);
    let Some(meta) = inspect(&path)? else {
        return Ok(Manifest::default());
    };
    if !is_indexed(index, MANIFEST_NAME) {
        bail!("{}: {ALIAS}", path.display());
    }
    if !meta.file_type().is_file() {
        bail!("{}: {NOT_REGULAR}", path.display());
    }
    let bytes = fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    Manifest::parse(&bytes)
        .map_err(|reason| anyhow!("{}: invalid manifest: {reason}", path.display()))
}

/// Renders every page into a new staging directory inside `out`.
fn stage(cmd: clap::Command, out: &Path) -> Result<(TempDir, Staged)> {
    let dir = tempfile::Builder::new()
        .prefix(STAGE_PREFIX)
        .tempdir_in(out)
        .with_context(|| format!("creating a staging directory in {}", out.display()))?;
    clap_mangen::generate_to(cmd, dir.path())
        .with_context(|| format!("rendering manpages into {}", dir.path().display()))?;
    let listing = || format!("listing {}", dir.path().display());
    let staged = fs::read_dir(dir.path())
        .with_context(listing)?
        .map(|entry| staged_page(&entry.with_context(listing)?))
        .collect::<Result<Staged>>()?;
    Ok((dir, staged))
}

/// Validates one staged entry against the page grammar and hashes it.
fn staged_page(entry: &DirEntry) -> Result<(String, String)> {
    let name = entry.file_name();
    let Some(page) = name.to_str().filter(|name| is_page_name(name)) else {
        bail!(
            "generator produced {}, which is not a valid page name; nothing was changed",
            name.display()
        );
    };
    let path = entry.path();
    let kind = entry
        .file_type()
        .with_context(|| format!("inspecting {}", path.display()))?;
    if !kind.is_file() {
        bail!("generator produced {page}, which is {NOT_REGULAR}; nothing was changed");
    }
    Ok((page.to_owned(), hash_file(&path)?))
}

fn active_state(
    path: &Path,
    indexed: bool,
    recorded: Option<&String>,
    desired: &str,
) -> Result<Active> {
    let Some(meta) = inspect(path)? else {
        return Ok(Active::Install);
    };
    if !indexed {
        return Ok(Active::Collision(ALIAS));
    }
    if !meta.file_type().is_file() {
        return Ok(Active::Collision(NOT_REGULAR));
    }
    let Some(recorded) = recorded else {
        return Ok(Active::Collision("not recorded in .bzr-manpages-v1"));
    };
    let current = hash_file(path)?;
    Ok(if current != *recorded {
        Active::Collision(MODIFIED)
    } else if current == desired {
        Active::Unchanged
    } else {
        Active::Install
    })
}

fn stale_state(path: &Path, indexed: bool, recorded: &str) -> Result<Stale> {
    let Some(meta) = inspect(path)? else {
        return Ok(Stale::Retire);
    };
    if !indexed {
        return Ok(Stale::Keep(ALIAS));
    }
    if !meta.file_type().is_file() {
        return Ok(Stale::Keep(NOT_REGULAR));
    }
    Ok(if hash_file(path)? == recorded {
        Stale::Remove
    } else {
        Stale::Keep(MODIFIED)
    })
}

fn preflight(
    out: &Path,
    index: &BTreeSet<OsString>,
    old: &Manifest,
    staged: &Staged,
) -> Result<Plan> {
    let mut plan = Plan::default();
    let mut collisions = Vec::new();
    for (name, desired) in staged {
        let path = out.join(name);
        let recorded = old.entries.get(name);
        match active_state(&path, is_indexed(index, name), recorded, desired)? {
            Active::Install => plan.install.push(name.clone()),
            Active::Unchanged => plan.unchanged += 1,
            Active::Collision(reason) => collisions.push(format!("  {}: {reason}", path.display())),
        }
    }
    for (name, recorded) in old
        .entries
        .iter()
        .filter(|(name, _)| !staged.contains_key(*name))
    {
        match stale_state(&out.join(name), is_indexed(index, name), recorded)? {
            Stale::Retire => {}
            Stale::Remove => plan.remove.push(name.clone()),
            Stale::Keep(reason) => plan.kept.push((name.clone(), reason)),
        }
    }
    if !collisions.is_empty() {
        bail!(
            "refusing to regenerate manpages in {}; these files are not proven generator \
             output:\n{}\nnothing was changed; move the listed files aside or choose a fresh \
             --out directory (see docs/dev/manpages.md)",
            out.display(),
            collisions.join("\n")
        );
    }
    Ok(plan)
}

fn rename_into(from: &Path, to: &Path) -> Result<()> {
    fs::rename(from, to).with_context(|| format!("installing {}; {RECOVERY_HINT}", to.display()))
}

fn apply(out: &Path, stage_dir: &Path, plan: &Plan, staged: Staged) -> Result<()> {
    for name in &plan.install {
        rename_into(&stage_dir.join(name), &out.join(name))?;
    }
    for name in &plan.remove {
        let path = out.join(name);
        fs::remove_file(&path)
            .with_context(|| format!("removing stale {}; {RECOVERY_HINT}", path.display()))?;
    }
    let manifest: PathBuf = stage_dir.join(MANIFEST_NAME);
    let record = Manifest { entries: staged }.render();
    fs::write(&manifest, record)
        .with_context(|| format!("writing {}; {RECOVERY_HINT}", manifest.display()))?;
    rename_into(&manifest, &out.join(MANIFEST_NAME))
}

#[cfg(test)]
#[path = "manpages_tests.rs"]
mod tests;
