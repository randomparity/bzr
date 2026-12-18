#[cfg(test)]
#[path = "parse_tests.rs"]
mod tests;
use anyhow::{bail, ensure, Result};

use super::record::Counts;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::record::DocTarget;

#[derive(Deserialize)]
struct Metadata {
    workspace_root: PathBuf,
    workspace_members: Vec<String>,
    packages: Vec<Package>,
}
#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    manifest_path: PathBuf,
    targets: Vec<CargoTarget>,
}
#[derive(Deserialize)]
struct CargoTarget {
    name: String,
    kind: Vec<String>,
    test: bool,
    doctest: bool,
}

pub struct Inventory {
    pub root: PathBuf,
    pub targets: Vec<Executable>,
    pub docs: BTreeMap<String, String>,
    pub binaries: BTreeMap<String, BTreeMap<String, PathBuf>>,
}

pub struct Executable {
    pub id: String,
    pub package: String,
    pub name: String,
    pub kind: Vec<String>,
    pub cwd: PathBuf,
    pub path: Option<PathBuf>,
}

pub fn inventory(text: &str) -> Result<Inventory> {
    let metadata: Metadata = serde_json::from_str(text)
        .map_err(|_| anyhow::anyhow!("invalid Cargo workspace metadata; check cargo version"))?;
    let mut inventory = Inventory {
        root: metadata.workspace_root,
        targets: Vec::new(),
        docs: BTreeMap::new(),
        binaries: BTreeMap::new(),
    };
    for package in metadata.packages {
        if !metadata.workspace_members.contains(&package.id) {
            continue;
        }
        let cwd = package
            .manifest_path
            .parent()
            .ok_or_else(|| anyhow::anyhow!("Cargo package has no parent directory"))?
            .to_path_buf();
        for target in package.targets {
            if target.doctest {
                ensure!(
                    inventory
                        .docs
                        .insert(
                            target.name.clone(),
                            format!("{}:doc:{}", package.name, target.name)
                        )
                        .is_none(),
                    "ambiguous workspace doctest heading"
                );
            }
            if target.test
                && target
                    .kind
                    .iter()
                    .any(|k| ["lib", "bin", "test"].contains(&k.as_str()))
            {
                let id = format!("{}:{}:{}", package.name, target.kind.join("+"), target.name);
                inventory.targets.push(Executable {
                    id,
                    package: package.id.clone(),
                    name: target.name,
                    kind: target.kind,
                    cwd: cwd.clone(),
                    path: None,
                });
            }
        }
    }
    ensure!(
        !inventory.targets.is_empty(),
        "workspace has no measurable executable targets"
    );
    Ok(inventory)
}

pub fn artifacts(text: &str, inventory: &mut Inventory) -> Result<()> {
    let mut finished = false;
    for line in text.lines() {
        let value: serde_json::Value = serde_json::from_str(line)
            .map_err(|_| anyhow::anyhow!("invalid Cargo build JSON; check message-format"))?;
        match value["reason"].as_str() {
            Some("build-finished") => {
                ensure!(
                    !finished && value["success"] == true,
                    "Cargo build did not finish successfully"
                );
                finished = true;
            }
            Some("compiler-artifact") => install_artifact(&value, inventory)?,
            Some(_) => {}
            None => bail!("Cargo build message lacks reason"),
        }
    }
    ensure!(finished, "Cargo build lacks completion record");
    for target in &inventory.targets {
        ensure!(
            target.path.is_some(),
            "{}: missing Cargo test executable",
            target.id
        );
    }
    Ok(())
}

fn install_artifact(value: &serde_json::Value, inventory: &mut Inventory) -> Result<()> {
    let Some(package) = value["package_id"].as_str() else {
        bail!("Cargo artifact lacks package id");
    };
    let Some(name) = value["target"]["name"].as_str() else {
        bail!("Cargo artifact lacks target name");
    };
    let Some(path) = value["executable"].as_str() else {
        return Ok(());
    };
    let kinds: Vec<String> = serde_json::from_value(value["target"]["kind"].clone())
        .map_err(|_| anyhow::anyhow!("Cargo artifact has invalid target kind"))?;
    if value["profile"]["test"] == true {
        if let Some(target) = inventory
            .targets
            .iter_mut()
            .find(|t| t.package == package && t.name == name && t.kind == kinds)
        {
            ensure!(
                target.path.is_none(),
                "{}: duplicate Cargo test executable",
                target.id
            );
            target.path = Some(path.into());
        }
    } else if kinds == ["bin"] {
        inventory
            .binaries
            .entry(package.into())
            .or_default()
            .insert(format!("CARGO_BIN_EXE_{name}"), path.into());
    }
    Ok(())
}

pub fn doctests(text: &str, inventory: &Inventory) -> Result<Vec<DocTarget>> {
    let mut targets = Vec::new();
    let mut heading = None;
    let mut seen = BTreeSet::new();
    for line in text.lines() {
        if let Some(name) = line.trim().strip_prefix("Doc-tests ") {
            ensure!(heading.is_none(), "doctest heading lacks summary");
            let id = inventory
                .docs
                .get(name)
                .ok_or_else(|| anyhow::anyhow!("unexpected Cargo doctest heading"))?;
            ensure!(seen.insert(id.clone()), "duplicate doctest target");
            heading = Some(id.clone());
        } else if line.starts_with("test result:") {
            let id = heading
                .take()
                .ok_or_else(|| anyhow::anyhow!("doctest summary lacks heading"))?;
            targets.push(DocTarget {
                id,
                counts: summary(line)?,
            });
        }
    }
    ensure!(
        heading.is_none() && targets.len() == inventory.docs.len(),
        "missing doctest coverage"
    );
    Ok(targets)
}

pub fn summary(text: &str) -> Result<Counts> {
    let lines: Vec<_> = text
        .lines()
        .filter(|line| line.starts_with("test result:"))
        .collect();
    ensure!(
        lines.len() == 1,
        "expected exactly one libtest summary; check harness output"
    );
    let body = lines[0]
        .strip_prefix("test result: ok. ")
        .ok_or_else(|| anyhow::anyhow!("libtest reported failure; fix failing tests"))?;
    let parts: Vec<_> = body.split(';').map(str::trim).collect();
    ensure!(
        parts.len() == 6,
        "truncated libtest summary; check harness output"
    );
    let mut counts = Vec::new();
    for (part, suffix) in parts.iter().zip([
        " passed",
        " failed",
        " ignored",
        " measured",
        " filtered out",
    ]) {
        let number = part
            .strip_suffix(suffix)
            .ok_or_else(|| anyhow::anyhow!("invalid libtest count label"))?;
        counts.push(
            number
                .parse::<u64>()
                .map_err(|_| anyhow::anyhow!("invalid libtest count"))?,
        );
    }
    let elapsed = parts[5]
        .strip_prefix("finished in ")
        .and_then(|s| s.strip_suffix('s'))
        .and_then(|s| s.parse::<f64>().ok());
    ensure!(
        elapsed.is_some_and(|s| s.is_finite() && s >= 0.0),
        "invalid libtest elapsed field"
    );
    if counts[1] != 0 {
        bail!("libtest count reports failed tests; fix failing tests");
    }
    let counts = Counts {
        passed: counts[0],
        failed: counts[1],
        ignored: counts[2],
        measured: counts[3],
        filtered: counts[4],
    };
    counts.total()?;
    Ok(counts)
}
