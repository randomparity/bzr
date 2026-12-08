#![expect(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use clap::CommandFactory;

use crate::manifest::MANIFEST_NAME;

#[test]
fn generate_man_writes_root_and_subcommand_pages() {
    let out = tempfile::tempdir().unwrap();

    super::generate_man(out.path()).unwrap();

    assert_non_empty_manpage(&out.path().join("bzr.1"));
    assert_non_empty_manpage(&out.path().join("bzr-bug.1"));
}

#[test]
fn generate_man_twice_installs_direct_clap_mangen_bytes() {
    let out = tempfile::tempdir().unwrap();
    let direct = tempfile::tempdir().unwrap();
    clap_mangen::generate_to(<bzr::cli::Cli as CommandFactory>::command(), direct.path()).unwrap();

    super::generate_man(out.path()).unwrap();
    super::generate_man(out.path()).unwrap();

    let mut installed = names(out.path());
    assert!(installed.remove(MANIFEST_NAME));
    assert_eq!(installed, names(direct.path()));
    for name in installed {
        assert_eq!(
            fs::read(out.path().join(&name)).unwrap(),
            fs::read(direct.path().join(&name)).unwrap(),
            "{name} differs from direct clap_mangen output"
        );
    }
}

fn names(dir: &Path) -> std::collections::BTreeSet<String> {
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect()
}

fn assert_non_empty_manpage(path: &Path) {
    assert!(path.is_file(), "expected generated file {}", path.display());
    let body = fs::read_to_string(path).unwrap();
    assert!(
        !body.trim().is_empty(),
        "expected generated manpage content in {}",
        path.display()
    );
    assert!(
        body.contains(".TH ") && body.contains(".SH NAME"),
        "expected roff manpage sections in {}",
        path.display()
    );
}
