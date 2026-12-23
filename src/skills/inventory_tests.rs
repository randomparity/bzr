#![expect(clippy::unwrap_used)]

use super::{embedded, inventory, records_from_payload, EmbeddedFile};

const ENTRY: &[u8] = b"---\ndescription: Example\n---\n";

#[test]
fn bundled_inventory_hash_matches_independent_framed_vector() {
    let records = records_from_payload(&[
        EmbeddedFile {
            relative_path: "bzr-z/é.txt",
            bytes: b"\x00data\xff",
        },
        EmbeddedFile {
            relative_path: "bzr-z/SKILL.md",
            bytes: ENTRY,
        },
    ])
    .unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].name, "bzr-z");
    assert_eq!(records[0].description, "Example");
    // Python hashlib + struct.pack('>Q', byte length), independently calculated.
    assert_eq!(
        records[0].sha256,
        "0577602c8e989386f5c29d1b674233c4923677277fc49b76730dd4680a0aaadb"
    );
}

#[test]
fn bundled_inventory_sorts_names_and_ignores_file_input_order() {
    let mut files = [
        EmbeddedFile {
            relative_path: "bzr-a-b/SKILL.md",
            bytes: ENTRY,
        },
        EmbeddedFile {
            relative_path: "bzr-a/SKILL.md",
            bytes: ENTRY,
        },
    ];
    let records = records_from_payload(&files).unwrap();
    assert_eq!(
        records.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["bzr-a", "bzr-a-b"]
    );
    files.reverse();
    assert_eq!(records_from_payload(&files).unwrap(), records);
}

#[test]
fn bundled_inventory_hash_separates_paths_content_and_boundaries() {
    let hash = |path, bytes| {
        records_from_payload(&[
            EmbeddedFile {
                relative_path: "bzr-z/SKILL.md",
                bytes: ENTRY,
            },
            EmbeddedFile {
                relative_path: path,
                bytes,
            },
        ])
        .unwrap()
        .remove(0)
        .sha256
    };
    assert_ne!(hash("bzr-z/a", b"bc"), hash("bzr-z/ab", b"c"));
    assert_ne!(hash("bzr-z/a", b"bc"), hash("bzr-z/a", b"bd"));
    assert_ne!(hash("bzr-z/a", b"bc"), hash("bzr-z/b", b"bc"));
    let record = records_from_payload(&[EmbeddedFile {
        relative_path: "bzr-z/SKILL.md",
        bytes: ENTRY,
    }])
    .unwrap()
    .remove(0);
    assert_eq!(
        record.sha256,
        "b4cd81471ce50299c0e3146355045d53d671c431fe0c1e96c7bcdf52e09fc7f3"
    );
}

#[test]
fn bundled_inventory_rejects_malformed_metadata_with_skill_and_remedy() {
    let invalid: &[&[u8]] = &[
        b"\xff",
        b"description: x\n---\n",
        b"---\ndescription: x\n",
        b"---\nname: bzr-z\n---\n",
        b"---\ndescription : Not canonical\n---\n",
        b"---\ndescription: \n---\n",
        b"---\ndescription:  \t\n---\n",
        b"---\ndescription: x\ndescription: y\n---\n",
        b"---\ndescription: Example\ndescription:\n---\n",
        b"---\ndescription:\ndescription: Example\n---\n",
        b"---\ndescription: Example\ndescription:missing-space\n---\n",
        b"---\ndescription: Example\ndescription:\tmissing-space\n---\n",
    ];
    for bytes in invalid {
        let error = records_from_payload(&[EmbeddedFile {
            relative_path: "bzr-z/SKILL.md",
            bytes,
        }])
        .unwrap_err()
        .to_string();
        assert!(error.contains("bzr-z"), "{error}");
        assert!(error.contains("rebuild"), "{error}");
    }
    let error = records_from_payload(&[EmbeddedFile {
        relative_path: "bzr-z/reference/file",
        bytes: b"data",
    }])
    .unwrap_err()
    .to_string();
    assert!(error.contains("bzr-z") && error.contains("SKILL.md") && error.contains("rebuild"));
}

#[test]
fn bundled_inventory_matches_compiled_names_and_provenance() {
    let records = inventory().unwrap();
    let mut names = embedded::skill_names();
    names.sort_unstable();
    assert_eq!(
        records.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        names
    );
    for record in records {
        assert!(!record.description.trim().is_empty());
        assert_eq!(record.source_version, env!("CARGO_PKG_VERSION"));
        assert_eq!(record.source_commit, env!("BZR_GIT_SHA"));
        assert_eq!(record.sha256.len(), 64);
    }
}

#[test]
fn bundled_inventory_preserves_inline_separators_and_canonical_keys() {
    let cases: &[(&[u8], &str)] = &[
        (
            b"---\ndescription: Read --- as a separator\n---\n",
            "Read --- as a separator",
        ),
        (
            b"---\ndescription : Outside\ndescription: Canonical\n---\n",
            "Canonical",
        ),
        (
            b"---\ndescription: Canonical\ndescription : Outside\n---\n",
            "Canonical",
        ),
    ];
    for (bytes, expected) in cases {
        let record = records_from_payload(&[EmbeddedFile {
            relative_path: "bzr-z/SKILL.md",
            bytes,
        }])
        .unwrap()
        .remove(0);
        assert_eq!(record.description, *expected);
    }
}
