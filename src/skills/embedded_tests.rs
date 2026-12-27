use super::embedded;

#[test]
fn embeds_all_current_skills_in_lexical_order() {
    let names = embedded::skill_names();

    assert_eq!(
        names,
        vec![
            "bzr-bulk-triage",
            "bzr-dependency-analysis",
            "bzr-dry-run-confirm",
            "bzr-file-bug",
            "bzr-find-related",
            "bzr-project-manager-reporting",
            "bzr-reference",
            "bzr-release-readiness",
            "bzr-release-tracking",
            "bzr-search-report",
            "bzr-setup",
            "bzr-triage-bug",
            "bzr-weekly-status",
        ]
    );
}

#[test]
fn embeds_normalized_payload_paths_and_each_skill_entrypoint() {
    let files = embedded::files();
    let paths: Vec<_> = files.iter().map(|file| file.relative_path).collect();

    assert!(paths.contains(&"bzr-reference/reference/commands.md"));
    assert!(paths
        .iter()
        .all(|path| !path.starts_with('/') && !path.contains('\\')));
    assert!(paths
        .iter()
        .all(|path| !path.split('/').any(|part| part == "..")));

    for skill in embedded::skill_names() {
        let entrypoints = paths
            .iter()
            .filter(|path| **path == format!("{skill}/SKILL.md"))
            .count();
        assert_eq!(entrypoints, 1, "{skill} must have one SKILL.md");
    }
}

#[test]
fn omits_repository_test_directories_from_the_embedded_payload() {
    for file in embedded::files() {
        let path = file.relative_path;
        assert!(
            !path
                .split_once('/')
                .is_some_and(|(_, within_skill)| within_skill.starts_with("tests/")),
            "embedded repository test file: {path}"
        );
    }
}

#[test]
fn embedded_files_never_reference_the_excluded_skill_test_directory() {
    for file in embedded::files() {
        let text = String::from_utf8_lossy(file.bytes);
        assert!(
            !text.contains("SKILL_ROOT/tests/") && !text.contains("SKILL_ROOT}/tests/"),
            "{} references a skill tests/ path that is not installed",
            file.relative_path
        );
    }
}

#[test]
fn embeds_complete_dependency_analysis_payload() {
    let paths: Vec<_> = embedded::files()
        .iter()
        .filter_map(|file| file.relative_path.strip_prefix("bzr-dependency-analysis/"))
        .collect();

    assert_eq!(
        paths,
        vec![
            "SKILL.md",
            "reference/cycle.collection.json",
            "reference/presentation-report.md",
            "scripts/analyze.py",
            "scripts/collect.py",
            "scripts/render.py",
        ]
    );
}

#[test]
fn embeds_complete_project_manager_reporting_payload() {
    let paths: Vec<_> = embedded::files()
        .iter()
        .filter_map(|file| {
            file.relative_path
                .strip_prefix("bzr-project-manager-reporting/")
        })
        .collect();

    assert_eq!(
        paths,
        vec![
            "SKILL.md",
            "assets/demo-prompt.txt",
            "assets/demo-report.md",
            "reference/artifact-safety.md",
            "reference/report-template.md",
        ]
    );
}
