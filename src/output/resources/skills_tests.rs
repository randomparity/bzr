#![expect(clippy::unwrap_used)]

use super::{
    write_skills_install, write_skills_install_preview, DestinationPreview, PreviewAction,
    SkillPreview, SkillsDestinationResult, SkillsInstallPreview, SkillsInstallResult,
    UnverifiedCheck, UnverifiedItem,
};
use crate::cli::AgentTarget;
use crate::types::OutputFormat;

fn install_result(project: Option<&str>) -> SkillsInstallResult {
    SkillsInstallResult {
        resource: crate::output::result_types::ResourceKind::Skills,
        action: "install".into(),
        agent: AgentTarget::All,
        scope: if project.is_some() {
            "project".into()
        } else {
            "global".into()
        },
        project: project.map(str::to_string),
        destinations: vec![
            SkillsDestinationResult {
                layout: "agents".into(),
                path: "/canonical/project/.agents/skills".into(),
                installed: vec!["bzr-bulk-triage".into(), "bzr-file-bug".into()],
            },
            SkillsDestinationResult {
                layout: "claude".into(),
                path: "/canonical/project/.claude/skills".into(),
                installed: vec!["bzr-bulk-triage".into(), "bzr-file-bug".into()],
            },
        ],
    }
}

fn render(result: &SkillsInstallResult, format: OutputFormat) -> String {
    let mut out = Vec::new();
    write_skills_install(result, format, None, &mut out);
    String::from_utf8(out).unwrap()
}

#[test]
fn table_names_each_installed_skill_and_destination() {
    let output = render(
        &install_result(Some("/canonical/project")),
        OutputFormat::Table,
    );

    assert_eq!(
        output,
        concat!(
            "+-----------------+-----------------------------------+\n",
            "| Skill           | Destination                       |\n",
            "+-----------------+-----------------------------------+\n",
            "| bzr-bulk-triage | /canonical/project/.agents/skills |\n",
            "+-----------------+-----------------------------------+\n",
            "| bzr-file-bug    | /canonical/project/.agents/skills |\n",
            "+-----------------+-----------------------------------+\n",
            "| bzr-bulk-triage | /canonical/project/.claude/skills |\n",
            "+-----------------+-----------------------------------+\n",
            "| bzr-file-bug    | /canonical/project/.claude/skills |\n",
            "+-----------------+-----------------------------------+\n",
        )
    );
}

#[test]
fn json_wraps_exact_project_install_data() {
    let output = render(
        &install_result(Some("/canonical/project")),
        OutputFormat::Json,
    );
    let data = crate::test_helpers::json_envelope_data(&output);

    assert_eq!(
        data,
        serde_json::json!({
            "resource": "skills",
            "action": "install",
            "agent": "all",
            "scope": "project",
            "project": "/canonical/project",
            "destinations": [
                {
                    "layout": "agents",
                    "path": "/canonical/project/.agents/skills",
                    "installed": ["bzr-bulk-triage", "bzr-file-bug"]
                },
                {
                    "layout": "claude",
                    "path": "/canonical/project/.claude/skills",
                    "installed": ["bzr-bulk-triage", "bzr-file-bug"]
                }
            ]
        })
    );
}

#[test]
fn ndjson_writes_one_bare_compact_result_line() {
    let output = render(
        &install_result(Some("/canonical/project")),
        OutputFormat::Ndjson,
    );

    assert_eq!(output.lines().count(), 1);
    assert!(!output.contains("schema_version"));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(output.trim()).unwrap()["scope"],
        "project"
    );
}

#[test]
fn global_json_uses_a_null_project() {
    let output = render(&install_result(None), OutputFormat::Json);
    let data = crate::test_helpers::json_envelope_data(&output);

    assert!(data["project"].is_null());
    assert_eq!(data["scope"], "global");
}

#[test]
fn json_preserves_canonical_paths_and_destination_and_skill_order() {
    let output = render(
        &install_result(Some("/canonical/project")),
        OutputFormat::Json,
    );
    let data = crate::test_helpers::json_envelope_data(&output);

    assert_eq!(data["project"], "/canonical/project");
    assert_eq!(data["destinations"][0]["layout"], "agents");
    assert_eq!(data["destinations"][1]["layout"], "claude");
    assert_eq!(
        data["destinations"][0]["installed"],
        serde_json::json!(["bzr-bulk-triage", "bzr-file-bug"])
    );
}

// ── terminal-control escaping (ADR 0065) ─────────────────────────

use crate::test_helpers::{
    assert_terminal_controls_escaped as assert_escaped, TERMINAL_CONTROL_PROBE as PROBE,
};

#[test]
fn skills_writer_table_escapes_terminal_controls() {
    let mut result = install_result(Some(PROBE));
    result.destinations[0].path = PROBE.into();
    result.destinations[0].installed = vec![PROBE.into()];

    assert_escaped(
        &render(&result, OutputFormat::Table),
        "write_skills_install",
    );
}

#[test]
fn mutation_marker_contract_skills_install() {
    for project in [Some("/canonical/project"), None] {
        for format in [OutputFormat::Json, OutputFormat::Ndjson] {
            let output = render(&install_result(project), format);
            let value = if format == OutputFormat::Json {
                crate::test_helpers::json_envelope_data(&output)
            } else {
                assert_eq!(output.lines().count(), 1);
                serde_json::from_str(&output).unwrap()
            };
            assert_eq!(value["resource"], "skills");
            assert_eq!(value["action"], "install");
            assert_eq!(value["agent"], "all");
            assert_eq!(value["project"], serde_json::json!(project));
            assert_eq!(value["destinations"].as_array().unwrap().len(), 2);
        }
    }
}

#[test]
fn skills_list_formats_preserve_the_bundled_record_contract() {
    let records: Vec<_> = ["bzr-a", "bzr-b"]
        .into_iter()
        .map(|name| super::SkillRecord {
            name: name.into(),
            description: "Example".into(),
            source_version: "0.11.1-dev".into(),
            source_commit: "unknown".into(),
            sha256: "a".repeat(64),
            installations: Vec::new(),
        })
        .collect();
    for format in [
        OutputFormat::Json,
        OutputFormat::Ndjson,
        OutputFormat::Table,
    ] {
        let mut out = Vec::new();
        super::write_skills_list(&records, format, None, &mut out);
        let out = String::from_utf8(out).unwrap();
        match format {
            OutputFormat::Json => assert_eq!(
                crate::test_helpers::json_envelope_data(&out),
                serde_json::to_value(&records).unwrap()
            ),
            OutputFormat::Ndjson => {
                let values: Vec<serde_json::Value> = out
                    .lines()
                    .map(|line| serde_json::from_str(line).unwrap())
                    .collect();
                assert_eq!(
                    serde_json::to_value(values).unwrap(),
                    serde_json::to_value(&records).unwrap()
                );
            }
            OutputFormat::Table => {
                for value in [
                    "Skill",
                    "Description",
                    "Version",
                    "Commit",
                    "SHA-256",
                    "bzr-a",
                    "bzr-b",
                    "Example",
                    "0.11.1-dev",
                    "unknown",
                    &"a".repeat(64),
                ] {
                    assert!(out.contains(value), "{out}");
                }
            }
        }
    }
}

#[test]
fn skills_list_scoped_formats_preserve_installations() {
    use super::{write_skills_list, InstallationRecord, InstallationStatus, SkillRecord};
    let records: Vec<_> = [
        InstallationStatus::Installed,
        InstallationStatus::Outdated,
        InstallationStatus::Missing,
        InstallationStatus::Foreign,
    ]
    .into_iter()
    .map(|status| SkillRecord {
        name: "bzr-example".into(),
        description: "Example".into(),
        source_version: "0.11.1-dev".into(),
        source_commit: "unknown".into(),
        sha256: "a".repeat(64),
        installations: vec![InstallationRecord {
            layout: "agents".into(),
            path: "/fixture/.agents/skills/bzr-example".into(),
            status,
        }],
    })
    .collect();
    let expected: Vec<_> = ["installed", "outdated", "missing", "foreign"]
        .into_iter()
        .map(|status| {
            serde_json::json!({
                "name":"bzr-example", "description":"Example",
                "source_version":"0.11.1-dev", "source_commit":"unknown",
                "sha256":"a".repeat(64),
                "installations":[{"layout":"agents",
                    "path":"/fixture/.agents/skills/bzr-example", "status":status}]
            })
        })
        .collect();
    let expected = serde_json::to_value(expected).unwrap();
    let mut json = Vec::new();
    write_skills_list(&records, OutputFormat::Json, None, &mut json);
    assert_eq!(
        crate::test_helpers::json_envelope_data(&String::from_utf8(json).unwrap()),
        expected
    );
    let mut ndjson = Vec::new();
    write_skills_list(&records, OutputFormat::Ndjson, None, &mut ndjson);
    let ndjson = String::from_utf8(ndjson).unwrap();
    let actual: Vec<serde_json::Value> = ndjson
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(serde_json::to_value(actual).unwrap(), expected);
    let mut table = Vec::new();
    write_skills_list(&records, OutputFormat::Table, None, &mut table);
    let table = String::from_utf8(table).unwrap();
    for field in [
        "Layout",
        "Destination",
        "Status",
        "agents",
        "installed",
        "outdated",
        "missing",
        "foreign",
        "/fixture/.agents/skills/bzr-example",
    ] {
        assert!(table.contains(field), "{table}");
    }
}

fn install_preview() -> SkillsInstallPreview {
    let refusal = Some("foreign\u{1b}[2J".to_string());
    SkillsInstallPreview {
        resource: crate::output::result_types::ResourceKind::Skills,
        action: crate::output::result_types::ActionKind::DryRun,
        agent: AgentTarget::Codex,
        scope: "project".into(),
        project: Some("/p\u{1b}".into()),
        refused: true,
        destinations: vec![DestinationPreview {
            layout: "agents".into(),
            path: "/p\u{1b}/.agents/skills".into(),
            action: PreviewAction::Create,
            reason: None,
            skills: vec![
                SkillPreview {
                    name: "bzr-file-bug".into(),
                    action: PreviewAction::Replace,
                    reason: None,
                },
                SkillPreview {
                    name: "bzr-reference".into(),
                    action: PreviewAction::Refuse,
                    reason: refusal,
                },
            ],
            unverified: vec![UnverifiedItem {
                check: UnverifiedCheck::StagingPermissions,
                detail: "detail\u{1b}".into(),
            }],
        }],
    }
}

fn render_preview(preview: &SkillsInstallPreview, format: OutputFormat) -> String {
    let mut out = Vec::new();
    write_skills_install_preview(preview, format, None, &mut out);
    String::from_utf8(out).unwrap()
}

#[test]
fn preview_table_escapes_paths_and_states_the_refusal() {
    let mut preview = install_preview();
    let output = render_preview(&preview, OutputFormat::Table);

    assert!(!output.contains('\u{1b}'), "{output}");
    let row = |name: &str| {
        let line = output.lines().find(|line| line.contains(name)).unwrap();
        line.split('|')
            .map(str::trim)
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(row("bzr-file-bug")[3..5], ["replace", ""]);
    assert_eq!(row("bzr-reference")[3..5], ["refuse", r"foreign\u{1b}[2J"]);
    assert!(output.ends_with(concat!(
        "Would create directory: /p\\u{1b}/.agents/skills\n",
        "Not verified for /p\\u{1b}/.agents/skills: detail\\u{1b}\n",
        "The install would stop without installing any skill.\n",
    )));

    preview.refused = false;
    preview.destinations[0].action = PreviewAction::Use;
    let output = render_preview(&preview, OutputFormat::Table);
    assert!(!output.contains("Would create directory"));
    assert!(!output.contains("The install would stop"));
}

#[test]
fn preview_machine_formats_carry_the_same_report() {
    let preview = install_preview();
    let json = render_preview(&preview, OutputFormat::Json);
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    let ndjson = render_preview(&preview, OutputFormat::Ndjson);
    assert_eq!(ndjson.lines().count(), 1);
    let ndjson: serde_json::Value = serde_json::from_str(&ndjson).unwrap();

    assert_eq!(json["data"], ndjson);
    assert_eq!(ndjson["action"], "dry-run");
    let destination = &ndjson["destinations"][0];
    assert_eq!(destination["unverified"][0]["check"], "staging-permissions");
    assert_eq!(destination["skills"][0]["reason"], serde_json::Value::Null);
}
