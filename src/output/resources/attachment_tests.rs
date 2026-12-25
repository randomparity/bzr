#![expect(clippy::unwrap_used)]

use super::*;
use crate::test_helpers::make_attachment;
use crate::types::{Attachment, Flag, OutputFormat};

fn output_attachment(id: u64, summary: &str) -> Attachment {
    make_attachment(id, 42, &format!("file_{id}.patch"), summary, None)
}

fn capture(format: OutputFormat, attachments: &[Attachment]) -> String {
    let mut buf = Vec::new();
    write_attachments(
        attachments,
        format,
        &crate::validation::fields::FieldProjection::none(),
        &mut buf,
    );
    String::from_utf8(buf).unwrap()
}

fn capture_batch(format: OutputFormat, result: &AttachmentBatchResult) -> (String, String) {
    let mut out = Vec::new();
    let mut err = Vec::new();
    write_attachment_batch(result, format, &mut out, &mut err);
    (
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn write_attachment_detail_shows_flags() {
    let mut a = output_attachment(10, "Fix patch");
    a.flags = vec![Flag {
        name: Some("review".into()),
        status: Some("+".into()),
        setter: Some("alice@example.com".into()),
        requestee: None,
    }];
    let mut buf = Vec::new();
    write_attachment(
        &a,
        OutputFormat::Table,
        &crate::validation::fields::FieldProjection::none(),
        &mut buf,
    );
    let output = String::from_utf8(buf).unwrap();

    assert!(output.contains("Flags"), "got: {output}");
    assert!(output.contains("review+"), "got: {output}");
}

#[test]
fn attachment_json_includes_flags_array() {
    let a = output_attachment(10, "Fix patch");
    let value = serde_json::to_value(&a).unwrap();
    // flags is always present (empty -> []), so consumers can rely on the key.
    assert_eq!(value["flags"], serde_json::json!([]));
}

#[test]
fn write_attachments_json_empty() {
    let attachments: Vec<Attachment> = vec![];
    let json = serde_json::to_string_pretty(&attachments).unwrap();
    assert_eq!(json, "[]");
}

#[test]
fn write_attachments_json_one_attachment() {
    let attachments = vec![output_attachment(10, "Fix patch")];
    let json = serde_json::to_string_pretty(&attachments).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed[0]["id"], 10);
    assert_eq!(parsed[0]["summary"], "Fix patch");
    assert_eq!(parsed[0]["file_name"], "file_10.patch");
    assert_eq!(parsed[0]["content_type"], "text/plain");
    assert_eq!(parsed[0]["size"], 1234);
}

#[test]
fn attachment_text_format_fields() {
    let att = output_attachment(10, "Fix patch");
    assert_eq!(att.file_name.as_deref(), Some("file_10.patch"));
    assert_eq!(att.content_type.as_deref(), Some("text/plain"));
    assert_eq!(att.size, Some(1234));
    assert_eq!(att.creator.as_deref(), Some("author@example.com"));
    assert_eq!(att.is_obsolete, Some(false));
    assert_eq!(att.is_private, Some(false));
}

#[test]
fn write_attachments_json_obsolete_and_private() {
    let mut att = output_attachment(11, "Old patch");
    att.is_obsolete = Some(true);
    att.is_private = Some(true);
    let json = serde_json::to_string(&att).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["is_obsolete"], true);
    assert_eq!(parsed["is_private"], true);
}

#[test]
fn write_attachments_table_empty_says_no_attachments() {
    let output = capture(OutputFormat::Table, &[]);
    assert!(output.contains("No attachments."));
}

#[test]
fn write_attachments_json_empty_renders_empty_array() {
    let output = capture(OutputFormat::Json, &[]);
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert!(parsed.is_array());
    assert_eq!(parsed.as_array().unwrap().len(), 0);
}

#[test]
fn write_attachments_table_renders_all_fields() {
    let mut att = output_attachment(7, "Helpful patch");
    att.is_obsolete = Some(true);
    att.is_private = Some(true);
    let output = capture(OutputFormat::Table, &[att]);
    assert!(output.contains("Attachment"));
    assert!(output.contains("#7"));
    assert!(output.contains("Helpful patch"));
    assert!(output.contains("[OBSOLETE]"));
    assert!(output.contains("[PRIVATE]"));
    assert!(output.contains("file_7.patch"));
    assert!(output.contains("text/plain"));
    assert!(output.contains("1234 bytes"));
    assert!(output.contains("Creator"));
    assert!(output.contains("author@example.com"));
    assert!(output.contains("Created"));
    assert!(output.contains("2025-03-01T09:00:00Z"));
}

#[test]
fn write_attachments_table_missing_optional_fields_render_dash() {
    let attachments = vec![Attachment {
        id: 8,
        bug_id: Some(42),
        file_name: Some("patché.txt".into()),
        summary: Some("Unicode summary — é".into()),
        content_type: Some("text/plain".into()),
        creator: None,
        creation_time: None,
        last_change_time: None,
        size: Some(0),
        is_obsolete: Some(false),
        is_private: Some(false),
        is_patch: Some(false),
        flags: Vec::new(),
        data: None,
    }];
    let output = capture(OutputFormat::Table, &attachments);
    assert!(output.contains("Unicode summary — é"));
    assert!(output.contains("patché.txt"));
    assert!(
        output.contains("Creator       -"),
        "expected dashed Creator field, got: {output}"
    );
    assert!(
        output.contains("Created       -"),
        "expected dashed Created field, got: {output}"
    );
    assert!(!output.contains("[OBSOLETE]"));
    assert!(!output.contains("[PRIVATE]"));
}

#[test]
fn write_attachments_table_renders_patch_tag() {
    let mut att = output_attachment(12, "Patch attachment");
    att.is_patch = Some(true);
    let output = capture(OutputFormat::Table, &[att]);
    assert!(output.contains("Attachment"));
    assert!(output.contains("#12"));
    assert!(output.contains("Patch attachment"));
    assert!(output.contains("[PATCH]"));
    assert!(!output.contains("[OBSOLETE]"));
    assert!(!output.contains("[PRIVATE]"));
}

#[test]
fn write_attachments_table_patch_tag_precedes_obsolete_and_private() {
    let mut att = output_attachment(13, "All flags");
    att.is_patch = Some(true);
    att.is_obsolete = Some(true);
    att.is_private = Some(true);
    let output = capture(OutputFormat::Table, &[att]);
    let patch_idx = output.find("[PATCH]").expect("[PATCH] tag should render");
    let obsolete_idx = output
        .find("[OBSOLETE]")
        .expect("[OBSOLETE] tag should render");
    let private_idx = output
        .find("[PRIVATE]")
        .expect("[PRIVATE] tag should render");
    assert!(patch_idx < obsolete_idx);
    assert!(obsolete_idx < private_idx);
}

#[test]
fn write_attachments_json_one_via_write() {
    let output = capture(OutputFormat::Json, &[output_attachment(99, "Json patch")]);
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed[0]["id"], 99);
    assert_eq!(parsed[0]["summary"], "Json patch");
    assert_eq!(parsed[0]["file_name"], "file_99.patch");
}

#[test]
fn write_attachments_does_not_emit_ansi_when_writing_to_buffer() {
    let output = capture(OutputFormat::Table, &[output_attachment(1, "p")]);
    assert!(
        !output.contains('\x1b'),
        "expected no ANSI escapes when writing to Vec<u8>: {output:?}",
    );
}

#[test]
fn attachment_batch_result_json_shape() {
    let result = AttachmentBatchResult {
        resource: crate::output::result_types::ResourceKind::Attachment,
        action: crate::output::result_types::ActionKind::Downloaded,
        out_dir: "./attachments".into(),
        bug_results: vec![BugDownloadResult {
            bug_id: 12345,
            status: TargetStatus::Ok,
            files: vec![DownloadedFile {
                attachment_id: 9876,
                path: "./attachments/12345/9876.patch.diff".into(),
                bytes: 4096,
            }],
            error: None,
        }],
        attachment_results: vec![],
        summary: BatchSummary {
            succeeded: 1,
            failed: 0,
            total_bytes: 4096,
        },
    };

    let json = serde_json::to_value(&result).unwrap();
    assert_eq!(json["out_dir"], "./attachments");
    assert_eq!(json["bug_results"][0]["bug_id"], 12345);
    assert_eq!(json["bug_results"][0]["status"], "ok");
    assert_eq!(json["bug_results"][0]["files"][0]["attachment_id"], 9876);
    assert_eq!(json["bug_results"][0]["files"][0]["bytes"], 4096);
    assert_eq!(json["summary"]["succeeded"], 1);
    assert_eq!(json["summary"]["total_bytes"], 4096);
}

#[test]
fn attachment_batch_result_omits_empty_optional_fields() {
    let result = AttachmentBatchResult {
        resource: crate::output::result_types::ResourceKind::Attachment,
        action: crate::output::result_types::ActionKind::Downloaded,
        out_dir: "./attachments".into(),
        bug_results: vec![BugDownloadResult {
            bug_id: 12345,
            status: TargetStatus::Ok,
            files: vec![],
            error: None,
        }],
        attachment_results: vec![AttachmentDownloadResult {
            attachment_id: 999,
            status: TargetStatus::Error,
            bug_id: None,
            path: None,
            bytes: None,
            error: Some("not found".into()),
        }],
        summary: BatchSummary {
            succeeded: 0,
            failed: 1,
            total_bytes: 0,
        },
    };
    let json = serde_json::to_value(&result).unwrap();
    let bug = &json["bug_results"][0];
    assert!(bug.get("files").is_none(), "files should skip when empty");
    assert!(bug.get("error").is_none(), "error should skip when None");
    let att = &json["attachment_results"][0];
    assert!(att.get("path").is_none());
    assert!(att.get("bytes").is_none());
    assert!(att.get("bug_id").is_none());
    assert_eq!(att["error"], "not found");
}

#[test]
fn target_status_serializes_lowercase() {
    assert_eq!(serde_json::to_string(&TargetStatus::Ok).unwrap(), "\"ok\"");
    assert_eq!(
        serde_json::to_string(&TargetStatus::Error).unwrap(),
        "\"error\"",
    );
}

fn sample_batch_result() -> AttachmentBatchResult {
    AttachmentBatchResult {
        resource: crate::output::result_types::ResourceKind::Attachment,
        action: crate::output::result_types::ActionKind::Downloaded,
        out_dir: "./attachments".into(),
        bug_results: vec![BugDownloadResult {
            bug_id: 12345,
            status: TargetStatus::Ok,
            files: vec![
                DownloadedFile {
                    attachment_id: 9876,
                    path: "./attachments/12345/9876.patch.diff".into(),
                    bytes: 4096,
                },
                DownloadedFile {
                    attachment_id: 9877,
                    path: "./attachments/12345/9877.trace.log".into(),
                    bytes: 2048,
                },
            ],
            error: None,
        }],
        attachment_results: vec![],
        summary: BatchSummary {
            succeeded: 2,
            failed: 0,
            total_bytes: 6144,
        },
    }
}

#[test]
fn write_attachment_batch_table_includes_summary() {
    let result = sample_batch_result();
    let (out, _err) = capture_batch(OutputFormat::Table, &result);
    assert!(out.contains("Bug #12345"), "missing bug header: {out}");
    assert!(
        out.contains("./attachments/12345/9876.patch.diff"),
        "missing file path: {out}",
    );
    assert!(out.contains("2 succeeded"), "missing summary line: {out}");
    assert!(out.contains("6144"), "missing total_bytes: {out}");
}

#[test]
fn write_attachment_batch_json_emits_typed_payload() {
    let result = sample_batch_result();
    let (out, _err) = capture_batch(OutputFormat::Json, &result);
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(&out);
    assert_eq!(parsed["summary"]["succeeded"], 2);
    assert_eq!(parsed["bug_results"][0]["files"][0]["attachment_id"], 9876);
}

#[test]
fn write_attachment_batch_table_bug_error_writes_to_err() {
    let result = AttachmentBatchResult {
        resource: crate::output::result_types::ResourceKind::Attachment,
        action: crate::output::result_types::ActionKind::Downloaded,
        out_dir: "./attachments".into(),
        bug_results: vec![BugDownloadResult {
            bug_id: 99999,
            status: TargetStatus::Error,
            files: vec![],
            error: Some("bug not found".into()),
        }],
        attachment_results: vec![],
        summary: BatchSummary {
            succeeded: 0,
            failed: 1,
            total_bytes: 0,
        },
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    write_attachment_batch_table(&result, &mut out, &mut err);
    let err_str = String::from_utf8(err).unwrap();
    let out_str = String::from_utf8(out).unwrap();
    assert!(
        err_str.contains("Bug #99999: bug not found"),
        "stderr should carry bug-error: {err_str}",
    );
    assert!(out_str.contains("0 succeeded, 1 failed"));
}

#[test]
fn write_attachment_batch_table_bug_error_with_partial_files() {
    let result = AttachmentBatchResult {
        resource: crate::output::result_types::ResourceKind::Attachment,
        action: crate::output::result_types::ActionKind::Downloaded,
        out_dir: "./attachments".into(),
        bug_results: vec![BugDownloadResult {
            bug_id: 12345,
            status: TargetStatus::Error,
            files: vec![DownloadedFile {
                attachment_id: 9876,
                path: "./attachments/12345/9876.a.txt".into(),
                bytes: 5,
            }],
            error: Some("write failed for #9877".into()),
        }],
        attachment_results: vec![],
        summary: BatchSummary {
            succeeded: 1,
            failed: 1,
            total_bytes: 5,
        },
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    write_attachment_batch_table(&result, &mut out, &mut err);
    let out_str = String::from_utf8(out).unwrap();
    let err_str = String::from_utf8(err).unwrap();
    assert!(
        err_str.contains("Bug #12345: write failed for #9877"),
        "stderr should carry bug-error: {err_str}",
    );
    assert!(
        out_str.contains("./attachments/12345/9876.a.txt") && out_str.contains("[partial]"),
        "stdout should list partial file with [partial] tag: {out_str}",
    );
}

#[test]
fn write_attachment_batch_table_attachment_error_writes_to_err() {
    let result = AttachmentBatchResult {
        resource: crate::output::result_types::ResourceKind::Attachment,
        action: crate::output::result_types::ActionKind::Downloaded,
        out_dir: "./attachments".into(),
        bug_results: vec![],
        attachment_results: vec![AttachmentDownloadResult {
            attachment_id: 4242,
            status: TargetStatus::Error,
            bug_id: None,
            path: None,
            bytes: None,
            error: Some("attachment 4242 not found".into()),
        }],
        summary: BatchSummary {
            succeeded: 0,
            failed: 1,
            total_bytes: 0,
        },
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    write_attachment_batch_table(&result, &mut out, &mut err);
    let err_str = String::from_utf8(err).unwrap();
    assert!(
        err_str.contains("Attachment #4242: attachment 4242 not found"),
        "stderr should carry attachment-error: {err_str}",
    );
}

#[test]
fn write_attachment_batch_table_attachment_ok_writes_path_and_bytes() {
    let result = AttachmentBatchResult {
        resource: crate::output::result_types::ResourceKind::Attachment,
        action: crate::output::result_types::ActionKind::Downloaded,
        out_dir: "./attachments".into(),
        bug_results: vec![],
        attachment_results: vec![AttachmentDownloadResult {
            attachment_id: 4242,
            status: TargetStatus::Ok,
            bug_id: Some(67890),
            path: Some("./attachments/67890/4242.extra.bin".into()),
            bytes: Some(256),
            error: None,
        }],
        summary: BatchSummary {
            succeeded: 1,
            failed: 0,
            total_bytes: 256,
        },
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    write_attachment_batch_table(&result, &mut out, &mut err);
    let out_str = String::from_utf8(out).unwrap();
    assert!(
        out_str.contains("Attachment") && out_str.contains("#4242"),
        "stdout should include attachment header: {out_str}",
    );
    assert!(out_str.contains("./attachments/67890/4242.extra.bin"));
    assert!(out_str.contains("256"));
}

#[test]
fn batch_summary_from_results_aggregates_correctly() {
    let bug_results = vec![
        BugDownloadResult {
            bug_id: 1,
            status: TargetStatus::Ok,
            files: vec![
                DownloadedFile {
                    attachment_id: 10,
                    path: "p1".into(),
                    bytes: 100,
                },
                DownloadedFile {
                    attachment_id: 11,
                    path: "p2".into(),
                    bytes: 200,
                },
            ],
            error: None,
        },
        BugDownloadResult {
            bug_id: 2,
            status: TargetStatus::Error,
            files: vec![],
            error: Some("missing".into()),
        },
    ];
    let attachment_results = vec![
        AttachmentDownloadResult {
            attachment_id: 30,
            status: TargetStatus::Ok,
            bug_id: Some(3),
            path: Some("p3".into()),
            bytes: Some(50),
            error: None,
        },
        AttachmentDownloadResult {
            attachment_id: 31,
            status: TargetStatus::Error,
            bug_id: None,
            path: None,
            bytes: None,
            error: Some("missing".into()),
        },
    ];
    let summary = BatchSummary::from_results(&bug_results, &attachment_results);
    assert_eq!(summary.succeeded, 3);
    assert_eq!(summary.failed, 2);
    assert_eq!(summary.total_bytes, 350);
}

// ── terminal-control escaping (ADR 0065) ─────────────────────────

use crate::test_helpers::{
    assert_terminal_controls_escaped as assert_escaped, TERMINAL_CONTROL_PROBE as PROBE,
};

#[test]
fn attachment_writers_table_escape_terminal_controls() {
    let mut attachment = output_attachment(1, PROBE);
    attachment.file_name = Some(PROBE.into());
    attachment.content_type = Some(PROBE.into());
    attachment.creator = Some(PROBE.into());
    attachment.creation_time = Some(PROBE.into());
    assert_escaped(
        &capture(OutputFormat::Table, &[attachment]),
        "write_attachments",
    );

    let mut result = sample_batch_result();
    result.bug_results[0].files[0].path = PROBE.into();
    let (out, _err) = capture_batch(OutputFormat::Table, &result);
    assert_escaped(&out, "write_attachment_batch_table successes");

    result.bug_results[0].status = TargetStatus::Error;
    result.bug_results[0].error = Some(PROBE.into());
    let (_out, err) = capture_batch(OutputFormat::Table, &result);
    assert_escaped(&err, "write_attachment_batch_table bug failures");

    result.attachment_results.push(AttachmentDownloadResult {
        attachment_id: 1,
        status: TargetStatus::Error,
        bug_id: None,
        path: None,
        bytes: None,
        error: Some(PROBE.into()),
    });
    let (_out, err) = capture_batch(OutputFormat::Table, &result);
    assert_escaped(&err, "write_attachment_batch_table attachment failures");
}

#[test]
fn upload_result_json_shape() {
    let result = UploadResult::new(10, 42, 1024);
    let json: serde_json::Value = serde_json::to_value(&result).unwrap();
    assert_eq!(json["id"], 10);
    assert_eq!(json["bug_id"], 42);
    assert_eq!(json["size"], 1024);
    assert_eq!(json["resource"], "attachment");
    assert_eq!(json["action"], "created");
}

#[test]
fn download_result_json_shape() {
    let result = DownloadResult::new(5, "patch.diff", 512);
    let json: serde_json::Value = serde_json::to_value(&result).unwrap();
    assert_eq!(json["id"], 5);
    assert_eq!(json["file"], "patch.diff");
    assert_eq!(json["resource"], "attachment");
    assert_eq!(json["action"], "downloaded");
}

#[test]
fn mutation_marker_contract_attachment_batch() {
    let mut result = sample_batch_result();
    for empty in [false, true] {
        if empty {
            result.bug_results.clear();
            result.attachment_results.clear();
            result.summary = BatchSummary {
                succeeded: 0,
                failed: 0,
                total_bytes: 0,
            };
        }
        for format in [OutputFormat::Json, OutputFormat::Ndjson] {
            let (output, error) = capture_batch(format, &result);
            assert!(error.is_empty());
            let value = if format == OutputFormat::Json {
                crate::test_helpers::json_envelope_data(&output)
            } else {
                assert_eq!(output.lines().count(), 1);
                serde_json::from_str(&output).unwrap()
            };
            assert_eq!(value["resource"], "attachment");
            assert_eq!(value["action"], "downloaded");
            assert_eq!(value["out_dir"], "./attachments");
            assert_eq!(
                value["bug_results"].as_array().unwrap().len(),
                usize::from(!empty)
            );
            assert!(value["attachment_results"].as_array().unwrap().is_empty());
            assert_eq!(value["summary"]["failed"], 0);
        }
    }
}
