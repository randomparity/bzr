//! Build script: embed the current git short SHA and the canonical skill
//! payload into the binary.

use std::{
    env,
    fmt::Write as _,
    fs, io,
    path::{Component, Path, PathBuf},
    process::Command,
};

struct PayloadFile {
    relative_path: String,
    source_path: PathBuf,
}

fn main() -> io::Result<()> {
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or_else(|| {
            io::Error::other("CARGO_MANIFEST_DIR is not set for the build script")
        })?);
    generate_embedded_skills(&manifest_dir)?;
    let sha = checkout_sha(&manifest_dir);
    println!(
        "cargo:rustc-env=BZR_GIT_SHA={}",
        sha.as_deref().unwrap_or("unknown")
    );
    Ok(())
}

fn checkout_sha(manifest_dir: &Path) -> Option<String> {
    if checkout_entry_absent(manifest_dir) {
        return None;
    }
    if let Some((git_dir, common_dir)) = checkout_dirs(manifest_dir) {
        for path in git_rerun_paths(&git_dir, &common_dir) {
            let watch = path.strip_prefix(manifest_dir).unwrap_or(&path);
            if let Some(value) = watch.to_str().filter(|value| !value.contains(['\r', '\n'])) {
                println!("cargo:rerun-if-changed={value}");
            } else {
                retry_git_lookup();
            }
        }
    } else {
        retry_git_lookup();
    }
    let output = git_rev_parse(manifest_dir, &["--short=8", "HEAD"]).unwrap_or_default();
    let sha = output.trim_end();
    if sha.len() >= 8 && sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(sha.to_owned())
    } else {
        retry_git_lookup();
        None
    }
}

fn checkout_entry_absent(manifest_dir: &Path) -> bool {
    manifest_dir
        .join(".git")
        .symlink_metadata()
        .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
}

fn retry_git_lookup() {
    // Cargo retries missing watch paths. The manifest is a file, so this path
    // stays missing without probing an untrusted or unrepresentable Git path.
    println!("cargo:rerun-if-changed=Cargo.toml/git-metadata");
}

fn checkout_dirs(manifest_dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let output = git_rev_parse(manifest_dir, &["--git-dir", "--git-common-dir"])?;
    // On Unix a CR before Git's LF can be the final byte of a directory name.
    #[cfg(unix)]
    let mut lines = output.split_terminator('\n');
    #[cfg(not(unix))]
    let mut lines = output.lines();
    let git_dir = lines.next()?;
    let common_dir = lines.next()?;
    if lines.next().is_some()
        || git_dir.is_empty()
        || common_dir.is_empty()
        || git_dir.contains('\r')
        || common_dir.contains('\r')
    {
        return None;
    }
    Some((manifest_dir.join(git_dir), manifest_dir.join(common_dir)))
}

fn git_rev_parse(manifest_dir: &Path, args: &[&str]) -> Option<String> {
    // Let Git discover the checkout so it applies its configured ownership policy.
    let mut git = Command::new("git");
    for key in [
        "GIT_DIR",
        "GIT_COMMON_DIR",
        "GIT_WORK_TREE",
        "GIT_IMPLICIT_WORK_TREE",
        "GIT_CEILING_DIRECTORIES",
        "GIT_DISCOVERY_ACROSS_FILESYSTEM",
        "GIT_NAMESPACE",
        "GIT_REFERENCE_BACKEND",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_QUARANTINE_PATH",
        "GIT_REPLACE_REF_BASE",
        "GIT_NO_REPLACE_OBJECTS",
        "GIT_SHALLOW_FILE",
        "GIT_GRAFT_FILE",
    ] {
        git.env_remove(key);
    }
    let output = git
        .current_dir(manifest_dir)
        .args(["rev-parse", "--is-inside-work-tree", "--show-prefix"])
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    // Accept data only when this same Git process discovered the manifest root.
    stdout
        .strip_prefix("true\n\n")
        .or_else(|| stdout.strip_prefix("true\r\n\r\n"))
        .map(str::to_owned)
}

fn git_rerun_paths(git_dir: &Path, common_dir: &Path) -> Vec<PathBuf> {
    let head = git_dir.join("HEAD");
    // Cargo follows HEAD symlinks, so the old target's mtime can hide a
    // regular-file-to-symlink conversion. Watch its directory for replacement.
    let mut paths = vec![head.clone(), git_dir.to_path_buf()];
    // Git resolves relative symlink refs against the common directory in a
    // linked worktree; a direct watch would be permanently missing to Cargo.
    if head.is_symlink() && !head.exists() {
        paths.remove(0);
    }
    let Some(reference) = read_symbolic_ref(&head) else {
        return paths;
    };
    paths.push(common_dir.join(reference));
    paths
}

fn read_symbolic_ref(head: &Path) -> Option<PathBuf> {
    let contents = fs::read_to_string(head).ok()?;
    let reference = contents.strip_prefix("ref: ")?.trim_end();
    let path = Path::new(reference);
    if reference.contains(['\n', '\r'])
        || path.is_absolute()
        || !path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
        || path.components().next() != Some(Component::Normal("refs".as_ref()))
    {
        return None;
    }
    Some(path.to_path_buf())
}

fn generate_embedded_skills(manifest_dir: &Path) -> io::Result<()> {
    // Installed instructions invoke skill-owned reporting programs (ADR 0145).
    let skills_dir = manifest_dir.join("content/skills");
    let files = collect_payload_files(&skills_dir)?;
    let manifest = render_manifest(&files)?;
    let out_dir = PathBuf::from(
        env::var_os("OUT_DIR")
            .ok_or_else(|| io::Error::other("OUT_DIR is not set for the build script"))?,
    );

    fs::write(out_dir.join("embedded_skills.rs"), manifest)
}

fn collect_payload_files(skills_dir: &Path) -> io::Result<Vec<PayloadFile>> {
    println!("cargo:rerun-if-changed={}", skills_dir.display());

    let metadata = fs::symlink_metadata(skills_dir)?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(invalid_payload(format!(
            "canonical skill payload must be a directory: {}",
            skills_dir.display()
        )));
    }

    let mut files = Vec::new();
    collect_regular_files(skills_dir, skills_dir, &mut files)?;
    if files.is_empty() {
        return Err(invalid_payload("canonical skill payload is empty"));
    }
    files.sort_by(|left, right| left.relative_path.cmp(&right.relative_path));
    validate_skill_entrypoints(&files)?;

    Ok(files)
}

fn collect_regular_files(
    skills_dir: &Path,
    directory: &Path,
    files: &mut Vec<PayloadFile>,
) -> io::Result<()> {
    let mut entries = fs::read_dir(directory)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    let at_skill_root = directory.parent() == Some(skills_dir);

    for entry in entries {
        let source_path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            return Err(invalid_payload(format!(
                "symbolic links are not allowed: {}",
                source_path.display()
            )));
        }
        let name = entry.file_name();
        if file_type.is_dir() {
            if name == "__pycache__" || (at_skill_root && name == "tests") {
                continue;
            }
            println!("cargo:rerun-if-changed={}", source_path.display());
            collect_regular_files(skills_dir, &source_path, files)?;
            continue;
        }
        if !file_type.is_file() {
            return Err(invalid_payload(format!(
                "only regular files are allowed: {}",
                source_path.display()
            )));
        }
        if name.as_encoded_bytes().ends_with(b".pyc") {
            continue;
        }

        let relative_path = normalized_relative_path(skills_dir, &source_path)?;
        println!("cargo:rerun-if-changed={}", source_path.display());
        files.push(PayloadFile {
            relative_path,
            source_path,
        });
    }

    Ok(())
}

fn normalized_relative_path(skills_dir: &Path, source_path: &Path) -> io::Result<String> {
    let relative_path = source_path.strip_prefix(skills_dir).map_err(|_| {
        invalid_payload(format!(
            "payload file escaped the canonical tree: {}",
            source_path.display()
        ))
    })?;
    let mut parts = Vec::new();
    for component in relative_path.components() {
        let Component::Normal(part) = component else {
            return Err(invalid_payload(format!(
                "payload path is not normalized: {}",
                relative_path.display()
            )));
        };
        let part = part.to_str().ok_or_else(|| {
            invalid_payload(format!(
                "payload path is not valid UTF-8: {}",
                relative_path.display()
            ))
        })?;
        parts.push(part);
    }
    if parts.len() < 2 {
        return Err(invalid_payload(format!(
            "payload files must be under a skill directory: {}",
            relative_path.display()
        )));
    }

    Ok(parts.join("/"))
}

fn validate_skill_entrypoints(files: &[PayloadFile]) -> io::Result<()> {
    let mut skills = Vec::new();
    for file in files {
        let Some((skill, _)) = file.relative_path.split_once('/') else {
            return Err(invalid_payload(format!(
                "payload file has no skill directory: {}",
                file.relative_path
            )));
        };
        if skills.last().is_none_or(|previous| *previous != skill) {
            skills.push(skill);
        }
    }

    for skill in skills {
        validate_skill_name(skill)?;
        let entrypoint = format!("{skill}/SKILL.md");
        if !files.iter().any(|file| file.relative_path == entrypoint) {
            return Err(invalid_payload(format!(
                "skill directory is missing SKILL.md: {skill}"
            )));
        }
    }

    Ok(())
}

fn validate_skill_name(skill: &str) -> io::Result<()> {
    let valid = !skill.is_empty()
        && skill.split('-').all(|segment| {
            !segment.is_empty()
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        });
    if valid {
        return Ok(());
    }
    Err(invalid_payload(format!(
        "skill directory name must contain lowercase ASCII alphanumeric segments separated by \
         single hyphens: {skill:?}"
    )))
}

fn render_manifest(files: &[PayloadFile]) -> io::Result<String> {
    let mut manifest = String::from("static EMBEDDED_FILES: &[EmbeddedFile] = &[\n");
    for file in files {
        let source_path = file.source_path.to_str().ok_or_else(|| {
            invalid_payload(format!(
                "payload path is not valid UTF-8: {}",
                file.source_path.display()
            ))
        })?;
        writeln!(
            manifest,
            "    EmbeddedFile {{ relative_path: {:?}, bytes: include_bytes!({source_path:?}) }},",
            file.relative_path
        )
        .map_err(|_| io::Error::other("could not write embedded skill manifest"))?;
    }
    manifest.push_str("];\n");
    Ok(manifest)
}

fn invalid_payload(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

#[cfg(test)]
#[path = "build_tests.rs"]
mod tests;
