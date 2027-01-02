#![expect(clippy::unwrap_used)]

use base64::Engine;
use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::cli::AttachmentAction;
use crate::test_helpers::{
    json_context, make_attachment, setup_empty_isolated_env, setup_isolated_env,
};
use crate::types::OutputFormat;

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn bug_attachments_response(bug_id: u64, atts: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "bugs": { bug_id.to_string(): atts },
    })
}

async fn mount_attachment(mock: &wiremock::MockServer, attachment: serde_json::Value) {
    let id = attachment["id"].as_u64().unwrap();
    Mock::given(method("GET"))
        .and(path(format!("/rest/bug/attachment/{id}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": { id.to_string(): attachment }
        })))
        .mount(mock)
        .await;
}

async fn mount_bug_attachments(
    mock: &wiremock::MockServer,
    bug_id: u64,
    attachments: &serde_json::Value,
) {
    let mut metadata = attachments.clone();
    for attachment in metadata.as_array_mut().unwrap() {
        attachment.as_object_mut().unwrap().remove("data");
    }
    Mock::given(method("GET"))
        .and(path(format!("/rest/bug/{bug_id}/attachment")))
        .and(wiremock::matchers::query_param("exclude_fields", "data"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(bug_attachments_response(bug_id, &metadata)),
        )
        .mount(mock)
        .await;
    for attachment in attachments.as_array().unwrap() {
        if attachment["data"].is_string() {
            mount_attachment(mock, attachment.clone()).await;
        }
    }
}

fn one_att(id: u64, bug_id: u64, file_name: &str, body: &[u8]) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "bug_id": bug_id,
        "file_name": file_name,
        "summary": file_name,
        "content_type": "text/plain",
        "creator": "dev@test.com",
        "creation_time": "2025-01-01T00:00:00Z",
        "last_change_time": "2025-01-01T00:00:00Z",
        "is_obsolete": false,
        "is_patch": false,
        "is_private": false,
        "size": body.len(),
        "data": b64(body),
    })
}

fn xmlrpc_one_att(id: u64, bug_id: u64, file_name: &str, body: &[u8]) -> String {
    format!(
        "<value><struct>\
            <member><name>id</name><value><int>{id}</int></value></member>\
            <member><name>bug_id</name><value><int>{bug_id}</int></value></member>\
            <member><name>file_name</name><value><string>{file_name}</string></value></member>\
            <member><name>summary</name><value><string>{file_name}</string></value></member>\
            <member><name>content_type</name><value><string>text/plain</string></value></member>\
            <member><name>creator</name><value><string>dev@test.com</string></value></member>\
            <member><name>creation_time</name><value><dateTime.iso8601>20250101T00:00:00</dateTime.iso8601></value></member>\
            <member><name>last_change_time</name><value><dateTime.iso8601>20250101T00:00:00</dateTime.iso8601></value></member>\
            <member><name>is_obsolete</name><value><int>0</int></value></member>\
            <member><name>is_patch</name><value><int>0</int></value></member>\
            <member><name>is_private</name><value><int>0</int></value></member>\
            <member><name>size</name><value><int>{}</int></value></member>\
            <member><name>data</name><value><base64>{}</base64></value></member>\
        </struct></value>",
        body.len(),
        b64(body),
    )
}

fn xmlrpc_bug_attachments_response(bug_id: u64, entries: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><methodResponse><params><param><value><struct>\
            <member><name>bugs</name><value><struct>\
                <member><name>{bug_id}</name><value><array><data>{entries}</data></array></value></member>\
            </struct></value></member>\
        </struct></value></param></params></methodResponse>"
    )
}

#[tokio::test]
async fn attachment_download_api_error_propagates() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/404"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "error": true,
            "code": 100,
            "message": "Attachment 404 does not exist."
        })))
        .mount(&mock)
        .await;

    let action = AttachmentAction::Download {
        ids: vec![404],
        bug_ids: vec![],
        out: None,
        out_dir: "./attachments".into(),
        ignore_obsolete: false,
    };
    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn attachment_download_validation_rejects_no_ids_no_bugs() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let action = AttachmentAction::Download {
        ids: vec![],
        bug_ids: vec![],
        out: None,
        out_dir: "./attachments".into(),
        ignore_obsolete: false,
    };
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_err(), "expected InputValidation");
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("specify at least one attachment ID"),
        "unexpected error: {msg}",
    );
}

#[tokio::test]
async fn attachment_download_validation_rejects_out_with_multiple_ids() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let action = AttachmentAction::Download {
        ids: vec![100, 200],
        bug_ids: vec![],
        out: Some("file.bin".into()),
        out_dir: "./attachments".into(),
        ignore_obsolete: false,
    };
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_err(), "expected InputValidation");
    let msg = result.unwrap_err().to_string();
    assert!(
        msg.contains("--out requires exactly one attachment ID"),
        "unexpected error: {msg}",
    );
}

#[tokio::test]
async fn write_one_attachment_streams_data_with_att_id_prefix() {
    let (mock, tmp, config_path) = setup_isolated_env().await;
    let client = crate::commands::runtime::shared::connect_and_configure(
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            crate::types::OutputFormat::Json,
            None,
        )
        .with_config_path_override(Some(config_path.clone())),
    )
    .await
    .unwrap();

    let mut att = make_attachment(
        9876,
        12345,
        "patch.diff",
        "Fix patch",
        Some(b64(b"Hello world")),
    );
    att.content_type = Some("text/x-diff".into());
    att.size = Some(11);
    att.is_patch = Some(true);
    let out_dir = tmp.path().to_string_lossy().into_owned();

    mount_attachment(&mock, serde_json::to_value(&att).unwrap()).await;

    let file = super::write_one_attachment(&client, &att, &out_dir)
        .await
        .unwrap();

    let expected_path = tmp.path().join("12345").join("9876.patch.diff");
    assert!(expected_path.exists(), "{expected_path:?} not found");
    assert_eq!(std::fs::read(&expected_path).unwrap(), b"Hello world");
    assert_eq!(file.attachment_id, 9876);
    assert_eq!(file.bytes, 11);
}

#[tokio::test]
async fn write_one_attachment_fetches_payload_from_metadata() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9876"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": {
                "9876": {
                    "id": 9876,
                    "bug_id": 12345,
                    "file_name": "patch.diff",
                    "summary": "Fix patch",
                    "content_type": "text/plain",
                    "size": 11,
                    "data": b64(b"Hello world")
                }
            }
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let client = crate::commands::runtime::shared::connect_and_configure(
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            crate::types::OutputFormat::Json,
            None,
        )
        .with_config_path_override(Some(config_path.clone())),
    )
    .await
    .unwrap();

    let mut att = make_attachment(9876, 12345, "patch.diff", "Fix patch", None);
    att.size = Some(11);
    let out_dir = tmp.path().to_string_lossy().into_owned();

    let file = super::write_one_attachment(&client, &att, &out_dir)
        .await
        .unwrap();

    assert_eq!(file.bytes, 11);
    let expected_path = tmp.path().join("12345").join("9876.patch.diff");
    assert!(expected_path.exists());
}

#[tokio::test]
async fn write_one_attachment_overwrites_existing_file() {
    let (mock, tmp, config_path) = setup_isolated_env().await;
    let client = crate::commands::runtime::shared::connect_and_configure(
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            crate::types::OutputFormat::Json,
            None,
        )
        .with_config_path_override(Some(config_path.clone())),
    )
    .await
    .unwrap();

    let dir = tmp.path().join("12345");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("9876.patch.diff"), b"OLD CONTENT").unwrap();

    let mut att = make_attachment(9876, 12345, "patch.diff", "v2", Some(b64(b"NEW CONTENT")));
    att.size = Some(11);
    let out_dir = tmp.path().to_string_lossy().into_owned();

    mount_attachment(&mock, serde_json::to_value(&att).unwrap()).await;

    super::write_one_attachment(&client, &att, &out_dir)
        .await
        .unwrap();

    let written = std::fs::read(dir.join("9876.patch.diff")).unwrap();
    assert_eq!(written, b"NEW CONTENT");
}

#[tokio::test]
async fn write_one_attachment_create_dir_error_names_destination() {
    let (mock, tmp, config_path) = setup_isolated_env().await;
    let client = crate::commands::runtime::shared::connect_and_configure(
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            crate::types::OutputFormat::Json,
            None,
        )
        .with_config_path_override(Some(config_path.clone())),
    )
    .await
    .unwrap();
    let out_file = tmp.path().join("not-a-directory");
    std::fs::write(&out_file, b"file").unwrap();
    let att = make_attachment(
        9876,
        12345,
        "patch.diff",
        "Fix patch",
        Some(b64(b"content")),
    );

    mount_attachment(&mock, serde_json::to_value(&att).unwrap()).await;

    let err = super::write_one_attachment(&client, &att, &out_file.to_string_lossy())
        .await
        .unwrap_err()
        .to_string();
    let expected_dir = out_file.join("12345");
    let expected_dir = expected_dir.to_string_lossy();

    assert!(
        err.contains("create attachment download directory") && err.contains(expected_dir.as_ref()),
        "error should name download directory, got: {err}"
    );
}

#[tokio::test]
async fn attachment_download_batch_per_bug_writes_per_bug_subdir() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    mount_bug_attachments(
        &mock,
        12345,
        &serde_json::json!([
            one_att(9876, 12345, "patch.diff", b"alpha"),
            one_att(9877, 12345, "trace.log", b"bravo charlie"),
        ]),
    )
    .await;

    let out_dir = tmp.path().to_string_lossy().into_owned();
    let action = AttachmentAction::Download {
        ids: vec![],
        bug_ids: vec![12345],
        out: None,
        out_dir: out_dir.clone(),
        ignore_obsolete: false,
    };

    let mut __io_a4 = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut __io_a4.writers(),
    )
    .await;

    let output = __io_a4.out_str().to_string();
    assert!(result.is_ok(), "expected ok, got {result:?}");

    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["summary"]["succeeded"], 2);
    assert_eq!(parsed["summary"]["failed"], 0);
    assert_eq!(parsed["summary"]["total_bytes"], 5 + 13);
    assert_eq!(parsed["bug_results"][0]["bug_id"], 12345);
    assert_eq!(parsed["bug_results"][0]["status"], "ok");

    assert!(tmp.path().join("12345").join("9876.patch.diff").exists());
    assert!(tmp.path().join("12345").join("9877.trace.log").exists());
    let p1 = std::fs::read(tmp.path().join("12345").join("9876.patch.diff")).unwrap();
    assert_eq!(p1, b"alpha");
}

#[tokio::test]
async fn attachment_download_batch_hybrid_streams_xmlrpc_without_rest_fallback() {
    let (mock, tmp, config_path) = setup_isolated_env().await;
    let entries = format!(
        "{}{}",
        xmlrpc_one_att(9876, 12345, "patch.diff", b"alpha"),
        xmlrpc_one_att(9877, 12345, "trace.log", b"bravo"),
    );

    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .and(wiremock::matchers::body_string_contains("<name>ids</name>"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(xmlrpc_bug_attachments_response(12345, &entries)),
        )
        .expect(1)
        .mount(&mock)
        .await;

    for (id, filename, bytes) in [
        (9876, "patch.diff", b"alpha".as_slice()),
        (9877, "trace.log", b"bravo".as_slice()),
    ] {
        let entry = xmlrpc_one_att(id, 12345, filename, bytes);
        let response = format!("<methodResponse><params><param><value><struct><member><name>attachments</name><value><struct><member><name>{id}</name>{entry}</member></struct></value></member></struct></value></param></params></methodResponse>");
        Mock::given(method("POST"))
            .and(path("/xmlrpc.cgi"))
            .and(wiremock::matchers::body_string_contains(
                "<name>attachment_ids</name>",
            ))
            .and(wiremock::matchers::body_string_contains(format!(
                "<int>{id}</int>"
            )))
            .respond_with(ResponseTemplate::new(200).set_body_string(response))
            .expect(1)
            .mount(&mock)
            .await;
    }

    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9876"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9877"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&mock)
        .await;

    let out_dir = tmp.path().to_string_lossy().into_owned();
    let action = AttachmentAction::Download {
        ids: vec![],
        bug_ids: vec![12345],
        out: None,
        out_dir,
        ignore_obsolete: false,
    };

    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            OutputFormat::Json,
            Some(crate::types::ApiMode::Hybrid),
        )
        .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;

    assert!(result.is_ok(), "expected ok, got {result:?}");
    assert_eq!(
        std::fs::read(tmp.path().join("12345").join("9876.patch.diff")).unwrap(),
        b"alpha",
    );
    assert_eq!(
        std::fs::read(tmp.path().join("12345").join("9877.trace.log")).unwrap(),
        b"bravo",
    );
}

#[tokio::test]
async fn attachment_download_batch_collision_filenames_resolved_by_att_id_prefix() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    mount_bug_attachments(
        &mock,
        12345,
        &serde_json::json!([
            one_att(9876, 12345, "trace.log", b"first"),
            one_att(9877, 12345, "trace.log", b"second"),
        ]),
    )
    .await;

    let out_dir = tmp.path().to_string_lossy().into_owned();
    let action = AttachmentAction::Download {
        ids: vec![],
        bug_ids: vec![12345],
        out: None,
        out_dir,
        ignore_obsolete: false,
    };

    let mut __io = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut __io.writers(),
    )
    .await;

    let _ = __io.out_str().to_string();
    assert!(result.is_ok(), "expected ok, got {result:?}");

    let p1 = tmp.path().join("12345").join("9876.trace.log");
    let p2 = tmp.path().join("12345").join("9877.trace.log");
    assert_eq!(std::fs::read(&p1).unwrap(), b"first");
    assert_eq!(std::fs::read(&p2).unwrap(), b"second");
}

#[tokio::test]
async fn attachment_download_batch_mixed_bug_and_positional_ids() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    mount_bug_attachments(
        &mock,
        12345,
        &serde_json::json!([one_att(9876, 12345, "patch.diff", b"from bug")]),
    )
    .await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/4242"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": {
                "4242": one_att(4242, 67890, "extra.bin", b"from positional"),
            }
        })))
        .mount(&mock)
        .await;

    let out_dir = tmp.path().to_string_lossy().into_owned();
    let action = AttachmentAction::Download {
        ids: vec![4242],
        bug_ids: vec![12345],
        out: None,
        out_dir: out_dir.clone(),
        ignore_obsolete: false,
    };

    let mut __io_a5 = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut __io_a5.writers(),
    )
    .await;

    let output = __io_a5.out_str().to_string();
    assert!(result.is_ok(), "expected ok, got {result:?}");

    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["summary"]["succeeded"], 2);
    assert_eq!(parsed["bug_results"][0]["bug_id"], 12345);
    assert_eq!(parsed["attachment_results"][0]["attachment_id"], 4242);
    assert_eq!(parsed["attachment_results"][0]["bug_id"], 67890);

    assert!(tmp.path().join("12345").join("9876.patch.diff").exists());
    assert!(tmp.path().join("67890").join("4242.extra.bin").exists());
}

#[tokio::test]
async fn attachment_download_batch_empty_bug_zero_files_success() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    mount_bug_attachments(&mock, 12345, &serde_json::json!([])).await;

    let out_dir = tmp.path().to_string_lossy().into_owned();
    let action = AttachmentAction::Download {
        ids: vec![],
        bug_ids: vec![12345],
        out: None,
        out_dir,
        ignore_obsolete: false,
    };

    let mut __io_a6 = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut __io_a6.writers(),
    )
    .await;

    let output = __io_a6.out_str().to_string();
    assert!(result.is_ok(), "expected ok, got {result:?}");
    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["bug_results"][0]["status"], "ok");
    assert_eq!(parsed["summary"]["succeeded"], 0);
    assert_eq!(parsed["summary"]["failed"], 0);
}

#[tokio::test]
async fn attachment_download_batch_legacy_single_id_unchanged() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9876"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": {
                "9876": one_att(9876, 12345, "patch.diff", b"legacy"),
            }
        })))
        .mount(&mock)
        .await;

    let out_path = tmp.path().join("downloaded.bin");
    let action = AttachmentAction::Download {
        ids: vec![9876],
        bug_ids: vec![],
        out: Some(out_path.to_string_lossy().into_owned()),
        out_dir: "./attachments".into(),
        ignore_obsolete: false,
    };

    let mut __io_a7 = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut __io_a7.writers(),
    )
    .await;

    let output = __io_a7.out_str().to_string();
    assert!(result.is_ok(), "expected ok, got {result:?}");

    // Legacy path emits DownloadResult, not AttachmentBatchResult — the
    // JSON has `id` at the top level, not `summary`.
    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["id"], 9876);
    assert_eq!(parsed["size"].as_u64().unwrap_or(0), 6);
    assert!(out_path.exists());
    assert_eq!(std::fs::read(&out_path).unwrap(), b"legacy");
}

#[tokio::test]
async fn attachment_download_single_out_dash_streams_bytes_without_result() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9876"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": {
                "9876": one_att(9876, 12345, "trace.bin", b"raw\0bytes\n"),
            }
        })))
        .mount(&mock)
        .await;

    let dash_path = std::path::Path::new("-");
    assert!(
        !dash_path.exists(),
        "stdout-mode test requires no pre-existing file named '-' in the cwd",
    );

    let action = AttachmentAction::Download {
        ids: vec![9876],
        bug_ids: vec![],
        out: Some("-".into()),
        out_dir: "./attachments".into(),
        ignore_obsolete: false,
    };
    let mut io = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut io.writers(),
    )
    .await;

    let wrote_dash_file = dash_path.exists();
    if wrote_dash_file {
        std::fs::remove_file(dash_path).unwrap();
    }

    assert!(result.is_ok(), "expected stdout download, got {result:?}");
    assert_eq!(io.out, b"raw\0bytes\n");
    assert!(
        io.err.is_empty(),
        "stderr should stay empty: {:?}",
        io.err_str()
    );
    assert!(
        !wrote_dash_file,
        "--out - must stream to stdout, not create a file named '-'",
    );
}

#[tokio::test]
async fn attachment_download_batch_bug_not_found_partial_failure() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    mount_bug_attachments(
        &mock,
        12345,
        &serde_json::json!([one_att(9876, 12345, "patch.diff", b"ok")]),
    )
    .await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/99999/attachment"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "error": true,
            "code": 101,
            "message": "Bug 99999 does not exist."
        })))
        .mount(&mock)
        .await;

    let out_dir = tmp.path().to_string_lossy().into_owned();
    let action = AttachmentAction::Download {
        ids: vec![],
        bug_ids: vec![12345, 99999],
        out: None,
        out_dir,
        ignore_obsolete: false,
    };

    let mut __io_a8 = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut __io_a8.writers(),
    )
    .await;

    let output = __io_a8.out_str().to_string();
    assert!(result.is_err(), "expected BatchPartialFailure");
    let err = result.unwrap_err();
    let exit = err.exit_code();
    assert_eq!(exit, 11, "expected exit 11, got {exit}: {err}");

    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["summary"]["succeeded"], 1);
    assert_eq!(parsed["summary"]["failed"], 1);
    let bugs = parsed["bug_results"].as_array().unwrap();
    assert_eq!(bugs[0]["bug_id"], 12345);
    assert_eq!(bugs[0]["status"], "ok");
    assert_eq!(bugs[1]["bug_id"], 99999);
    assert_eq!(bugs[1]["status"], "error");
}

#[tokio::test]
async fn attachment_download_batch_creates_out_dir_before_connect() {
    let (tmp, config_path) = setup_empty_isolated_env();
    let out_dir = tmp.path().join("downloaded");
    let action = AttachmentAction::Download {
        ids: vec![9876],
        bug_ids: vec![12345],
        out: None,
        out_dir: out_dir.to_string_lossy().into_owned(),
        ignore_obsolete: false,
    };

    let mut io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut io.writers(),
    )
    .await;

    assert!(
        result.is_err(),
        "missing config should still fail after preflight"
    );
    assert!(
        out_dir.is_dir(),
        "batch download should create out_dir before connecting"
    );
}

#[tokio::test]
async fn attachment_download_batch_all_targets_fail_still_exit_11() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/99999/attachment"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "error": true,
            "code": 101,
            "message": "Bug 99999 does not exist."
        })))
        .mount(&mock)
        .await;

    let out_dir = tmp.path().to_string_lossy().into_owned();
    let action = AttachmentAction::Download {
        ids: vec![],
        bug_ids: vec![99999],
        out: None,
        out_dir,
        ignore_obsolete: false,
    };
    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_err(), "expected BatchPartialFailure");
    let err = result.unwrap_err();
    let exit = err.exit_code();
    assert_eq!(exit, 11, "all-fail still uses BatchPartialFailure: {err}");
}

#[tokio::test]
async fn attachment_download_batch_obsolete_attachments_included() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    let mut obsolete = one_att(9876, 12345, "old.patch", b"obsolete content");
    obsolete["is_obsolete"] = serde_json::json!(true);
    mount_bug_attachments(&mock, 12345, &serde_json::json!([obsolete])).await;

    let out_dir = tmp.path().to_string_lossy().into_owned();
    let action = AttachmentAction::Download {
        ids: vec![],
        bug_ids: vec![12345],
        out: None,
        out_dir: out_dir.clone(),
        ignore_obsolete: false,
    };

    let mut __io2 = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut __io2.writers(),
    )
    .await;

    let _ = __io2.out_str().to_string();
    assert!(result.is_ok(), "expected ok, got {result:?}");
    assert!(tmp.path().join("12345").join("9876.old.patch").exists());
}

#[tokio::test]
async fn download_bug_ignore_obsolete_skips_obsolete_attachments() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    let mut obsolete = one_att(9876, 12345, "old.patch", b"obsolete content");
    obsolete["is_obsolete"] = serde_json::json!(true);
    let current = one_att(9877, 12345, "current.patch", b"current content");
    mount_bug_attachments(&mock, 12345, &serde_json::json!([obsolete, current])).await;

    let out_dir = tmp.path().to_string_lossy().into_owned();
    let action = AttachmentAction::Download {
        ids: vec![],
        bug_ids: vec![12345],
        out: None,
        out_dir: out_dir.clone(),
        ignore_obsolete: true,
    };

    let mut io = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut io.writers(),
    )
    .await;

    let output = io.out_str().to_string();
    assert!(result.is_ok(), "expected ok, got {result:?}");

    let parsed = crate::test_helpers::json_envelope_data(&output);
    let files = parsed["bug_results"][0]["files"].as_array().unwrap();
    assert_eq!(files.len(), 1, "expected only the non-obsolete attachment");
    assert_eq!(files[0]["attachment_id"], 9877);

    assert!(!tmp.path().join("12345").join("9876.old.patch").exists());
    assert!(tmp.path().join("12345").join("9877.current.patch").exists());
}

#[tokio::test]
async fn download_ignore_obsolete_leaves_positional_ids_alone() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    mount_bug_attachments(
        &mock,
        12345,
        &serde_json::json!([one_att(1111, 12345, "kept.patch", b"kept")]),
    )
    .await;

    let mut positional_obsolete = one_att(9876, 67890, "obsolete.patch", b"still fetched");
    positional_obsolete["is_obsolete"] = serde_json::json!(true);
    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9876"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": { "9876": positional_obsolete }
        })))
        .mount(&mock)
        .await;

    let out_dir = tmp.path().to_string_lossy().into_owned();
    let action = AttachmentAction::Download {
        ids: vec![9876],
        bug_ids: vec![12345],
        out: None,
        out_dir,
        ignore_obsolete: true,
    };

    let mut io = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut io.writers(),
    )
    .await;

    assert!(result.is_ok(), "expected ok, got {result:?}");
    assert!(tmp
        .path()
        .join("67890")
        .join("9876.obsolete.patch")
        .exists());
}

#[tokio::test]
async fn download_bug_ignore_obsolete_keeps_attachment_missing_is_obsolete() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    let mut missing_flag = one_att(9876, 12345, "no-flag.patch", b"no obsolete flag");
    missing_flag.as_object_mut().unwrap().remove("is_obsolete");
    mount_bug_attachments(&mock, 12345, &serde_json::json!([missing_flag])).await;

    let out_dir = tmp.path().to_string_lossy().into_owned();
    let action = AttachmentAction::Download {
        ids: vec![],
        bug_ids: vec![12345],
        out: None,
        out_dir,
        ignore_obsolete: true,
    };

    let mut io = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut io.writers(),
    )
    .await;

    assert!(result.is_ok(), "expected ok, got {result:?}");
    assert!(
        tmp.path().join("12345").join("9876.no-flag.patch").exists(),
        "an attachment with an absent is_obsolete field must be kept under --ignore-obsolete",
    );
}

#[tokio::test]
async fn download_bug_all_obsolete_succeeds_with_no_files() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    let mut obsolete = one_att(9876, 12345, "old.patch", b"obsolete content");
    obsolete["is_obsolete"] = serde_json::json!(true);
    mount_bug_attachments(&mock, 12345, &serde_json::json!([obsolete])).await;

    let out_dir = tmp.path().to_string_lossy().into_owned();
    let action = AttachmentAction::Download {
        ids: vec![],
        bug_ids: vec![12345],
        out: None,
        out_dir,
        ignore_obsolete: true,
    };

    let mut io = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut io.writers(),
    )
    .await;

    let output = io.out_str().to_string();
    assert!(result.is_ok(), "expected ok, got {result:?}");

    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["bug_results"][0]["status"], "ok");
    // `files` is omitted from the JSON entirely when empty (see
    // `#[serde(skip_serializing_if = "Vec::is_empty")]` on
    // `BugDownloadResult::files`), so an empty result is a missing key,
    // not an empty array.
    assert!(
        parsed["bug_results"][0]
            .get("files")
            .is_none_or(|f| f.as_array().is_some_and(std::vec::Vec::is_empty)),
        "expected no files, got {:?}",
        parsed["bug_results"][0]["files"]
    );
    assert_eq!(parsed["summary"]["succeeded"], 0);
    assert_eq!(parsed["summary"]["failed"], 0);
}

#[tokio::test]
async fn attachment_download_batch_data_missing_falls_back_via_get() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    // Listing returns the attachment metadata WITHOUT data.
    let mut att = one_att(9876, 12345, "patch.diff", b"x");
    att.as_object_mut().unwrap().remove("data");
    mount_bug_attachments(&mock, 12345, &serde_json::json!([att])).await;

    // Fallback fetch DOES return data.
    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9876"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": {
                "9876": one_att(9876, 12345, "patch.diff", b"fallback"),
            }
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let out_dir = tmp.path().to_string_lossy().into_owned();
    let action = AttachmentAction::Download {
        ids: vec![],
        bug_ids: vec![12345],
        out: None,
        out_dir,
        ignore_obsolete: false,
    };

    let mut __io3 = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut __io3.writers(),
    )
    .await;

    let _ = __io3.out_str().to_string();
    assert!(result.is_ok(), "expected ok, got {result:?}");
    let written = std::fs::read(tmp.path().join("12345").join("9876.patch.diff")).unwrap();
    assert_eq!(written, b"fallback");
}

#[cfg(unix)]
#[tokio::test]
async fn attachment_download_batch_top_level_out_dir_unwritable_fails_fast() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    // /dev/null/attachments — create_dir_all on a path under /dev/null
    // (which is a character device, not a directory) → ENOTDIR.
    let action = AttachmentAction::Download {
        ids: vec![],
        bug_ids: vec![12345],
        out: None,
        out_dir: "/dev/null/attachments".into(),
        ignore_obsolete: false,
    };
    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_err(), "expected Io");
    let err = result.unwrap_err();
    let exit = err.exit_code();
    assert_eq!(exit, 6, "expected Io exit 6 (fail-fast), got {exit}: {err}");
}

#[tokio::test]
async fn write_one_attachment_invalid_base64_returns_data_integrity() {
    let (mock, tmp, config_path) = setup_isolated_env().await;
    let client = crate::commands::runtime::shared::connect_and_configure(
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            crate::types::OutputFormat::Json,
            None,
        )
        .with_config_path_override(Some(config_path.clone())),
    )
    .await
    .unwrap();

    let mut att = make_attachment(
        9876,
        12345,
        "patch.diff",
        "broken",
        Some("not valid base64 !!".into()),
    );
    att.size = Some(0);
    let out_dir = tmp.path().to_string_lossy().into_owned();

    mount_attachment(&mock, serde_json::to_value(&att).unwrap()).await;

    let result = super::write_one_attachment(&client, &att, &out_dir).await;
    assert!(result.is_err(), "expected DataIntegrity for invalid base64");
    let err = result.unwrap_err();
    assert!(
        matches!(err, crate::error::BzrError::DataIntegrity(_)),
        "expected DataIntegrity, got {err}",
    );
    let msg = err.to_string();
    assert!(
        msg.contains("decode attachment #9876"),
        "expected decode error message including att-id, got: {msg}",
    );
}

#[tokio::test]
async fn write_one_attachment_without_bug_id_returns_data_integrity() {
    let (_mock, tmp, config_path) = setup_isolated_env().await;
    let client = crate::commands::runtime::shared::connect_and_configure(
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            crate::types::OutputFormat::Json,
            None,
        )
        .with_config_path_override(Some(config_path.clone())),
    )
    .await
    .unwrap();

    let mut att = make_attachment(9876, 12345, "patch.diff", "missing bug", Some(b64(b"x")));
    att.bug_id = None;
    let out_dir = tmp.path().to_string_lossy().into_owned();

    let err = super::write_one_attachment(&client, &att, &out_dir)
        .await
        .unwrap_err();

    assert!(
        matches!(err, crate::error::BzrError::DataIntegrity(_)),
        "expected DataIntegrity, got {err}",
    );
    assert!(
        err.to_string().contains("has no bug_id"),
        "unexpected error: {err}",
    );
}

#[tokio::test]
async fn write_one_attachment_without_file_name_returns_data_integrity() {
    let (_mock, tmp, config_path) = setup_isolated_env().await;
    let client = crate::commands::runtime::shared::connect_and_configure(
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            crate::types::OutputFormat::Json,
            None,
        )
        .with_config_path_override(Some(config_path.clone())),
    )
    .await
    .unwrap();

    let mut att = make_attachment(9876, 12345, "patch.diff", "missing name", Some(b64(b"x")));
    att.file_name = None;
    let out_dir = tmp.path().to_string_lossy().into_owned();

    let err = super::write_one_attachment(&client, &att, &out_dir)
        .await
        .unwrap_err();

    assert!(
        matches!(err, crate::error::BzrError::DataIntegrity(_)),
        "expected DataIntegrity, got {err}",
    );
    assert!(
        err.to_string().contains("has no file_name"),
        "unexpected error: {err}",
    );
}

// ── filename sanitization (path traversal) ──────────────────────────

#[test]
fn safe_basename_strips_directory_components() {
    assert_eq!(super::safe_basename("normal.txt").unwrap(), "normal.txt");
    assert_eq!(super::safe_basename("../../etc/passwd").unwrap(), "passwd");
    assert_eq!(super::safe_basename("/etc/passwd").unwrap(), "passwd");
    assert_eq!(super::safe_basename("a/b/c.diff").unwrap(), "c.diff");
}

#[test]
fn safe_basename_rejects_names_without_a_basename() {
    assert!(super::safe_basename("").is_err());
    assert!(super::safe_basename("..").is_err());
    assert!(super::safe_basename(".").is_err());
    assert!(super::safe_basename("foo/..").is_err());
}

#[test]
fn single_download_dest_honors_explicit_out_verbatim() {
    let dest = super::single_download_dest(Some("/tmp/user/chosen.bin"), "server.txt").unwrap();
    assert_eq!(dest, std::path::Path::new("/tmp/user/chosen.bin"));
}

#[test]
fn single_download_dest_sanitizes_server_filename_when_no_out() {
    let dest = super::single_download_dest(None, "../../escape.txt").unwrap();
    assert_eq!(dest, std::path::Path::new("escape.txt"));
}

#[tokio::test]
async fn write_one_attachment_sanitizes_server_filename_with_separators() {
    let (mock, tmp, config_path) = setup_isolated_env().await;
    let client = crate::commands::runtime::shared::connect_and_configure(
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            crate::types::OutputFormat::Json,
            None,
        )
        .with_config_path_override(Some(config_path.clone())),
    )
    .await
    .unwrap();

    let att = make_attachment(7, 42, "sub/dir/escape.txt", "evil", Some(b64(b"data")));
    let out_dir = tmp.path().to_string_lossy().into_owned();

    mount_attachment(&mock, serde_json::to_value(&att).unwrap()).await;

    let file = super::write_one_attachment(&client, &att, &out_dir)
        .await
        .unwrap();

    let expected = tmp.path().join("42").join("7.escape.txt");
    assert_eq!(std::path::Path::new(&file.path), expected);
    assert!(expected.exists(), "{expected:?} not found");
}

// Control characters are legal in a POSIX file name but not on Windows, so the
// on-disk half of this test is Unix-only. The escaping it proves is not.
#[cfg(unix)]
#[tokio::test]
async fn attachment_download_single_table_escapes_destination_in_message() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9876"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": {
                "9876": one_att(9876, 12345, "patch.diff", b"body"),
            }
        })))
        .mount(&mock)
        .await;

    // Without `--out` the destination is the server's `file_name` reduced by
    // `safe_basename`, which rejects traversal but not control characters — so this
    // is the destination string a hostile server produces. `--out` only keeps the
    // write inside the temp dir instead of the test process's cwd.
    let out_path = tmp.path().join("boom\u{1b}[2Jpatch.diff");
    let action = AttachmentAction::Download {
        ids: vec![9876],
        bug_ids: vec![],
        out: Some(out_path.to_string_lossy().into_owned()),
        out_dir: "./attachments".into(),
        ignore_obsolete: false,
    };

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __io.writers(),
    )
    .await;
    assert!(result.is_ok(), "expected ok, got {result:?}");

    let out = __io.out_str();
    assert!(
        out.contains("\\u{1b}[2J"),
        "the destination must be escaped for display: {out:?}"
    );
    assert!(
        !out.contains('\u{1b}'),
        "no raw ESC may reach the terminal: {out:?}"
    );
    assert!(out_path.exists(), "the real path is still written verbatim");
}

#[cfg(unix)]
#[tokio::test]
async fn attachment_download_single_json_keeps_raw_destination() {
    let (mock, tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9876"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": {
                "9876": one_att(9876, 12345, "patch.diff", b"body"),
            }
        })))
        .mount(&mock)
        .await;

    // The escape is display-only: `DownloadResult.file` is the published `--json`
    // schema and must name the file that was actually written, byte for byte.
    let out_path = tmp.path().join("boom\u{1b}[2Jpatch.diff");
    let action = AttachmentAction::Download {
        ids: vec![9876],
        bug_ids: vec![],
        out: Some(out_path.to_string_lossy().into_owned()),
        out_dir: "./attachments".into(),
        ignore_obsolete: false,
    };

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::attachment::execute(
        &action,
        &json_context(&config_path),
        &mut __io.writers(),
    )
    .await;
    assert!(result.is_ok(), "expected ok, got {result:?}");

    let parsed = crate::test_helpers::json_envelope_data(__io.out_str());
    assert_eq!(
        parsed["file"].as_str().unwrap(),
        out_path.to_string_lossy(),
        "the JSON file must stay the real, unescaped destination"
    );
}

#[tokio::test]
async fn attachment_download_truncated_response_preserves_file_and_stdout() {
    let (mock, tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9876"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"{"attachments":{"9876":{"id":9876,"file_name":"broken.bin","data":"QQ=="}"#,
        ))
        .mount(&mock)
        .await;
    let destination = tmp.path().join("existing.bin");
    std::fs::write(&destination, b"original bytes").unwrap();
    for output in [destination.to_str().unwrap(), "-"] {
        let action = AttachmentAction::Download {
            ids: vec![9876],
            bug_ids: vec![],
            out: Some(output.into()),
            out_dir: tmp.path().to_string_lossy().into_owned(),
            ignore_obsolete: false,
        };
        let mut io = crate::test_helpers::CapturedIo::new();
        let result = crate::commands::attachment::execute(
            &action,
            &json_context(&config_path),
            &mut io.writers(),
        )
        .await;
        assert!(result.is_err());
        assert!(io.out.is_empty());
        assert_eq!(std::fs::read(&destination).unwrap(), b"original bytes");
    }
}

#[tokio::test]
async fn download_bug_ownership_rest() {
    let (mock, tmp, config) = setup_isolated_env().await;
    let first = one_att(1, 43, "first", b"a");
    let mut other = one_att(2, 7, "other", b"b");
    other["is_obsolete"] = true.into();
    let mut missing = other.clone();
    let before_missing = one_att(3, 44, "before", b"c");
    missing.as_object_mut().unwrap().remove("bug_id");
    let flat = one_att(4, 46, "flat", b"ok");
    for (id, body) in [
        (42, serde_json::json!({"bugs":{"7":[]}})),
        (43, serde_json::json!({"bugs":{"43":[first,other]}})),
        (
            44,
            serde_json::json!({"bugs":{"44":[before_missing, missing]}}),
        ),
        (45, serde_json::json!({"bugs":{"45":[]}})),
        (46, serde_json::json!({"bugs":{}, "attachments":[flat]})),
    ] {
        Mock::given(path(format!("/rest/bug/{id}/attachment")))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&mock)
            .await;
    }
    mount_attachment(&mock, first).await;
    mount_attachment(&mock, before_missing).await;
    mount_attachment(&mock, flat).await;
    check_ownership_batch(&config, tmp.path(), crate::types::ApiMode::Rest).await;
    assert_eq!(std::fs::read(tmp.path().join("46/4.flat")).unwrap(), b"ok");
    for req in mock.received_requests().await.unwrap() {
        assert!(
            !req.url.path().starts_with("/rest/bug/attachment/")
                || req.url.path() == "/rest/bug/attachment/4"
        );
    }
}

#[tokio::test]
async fn download_bug_ownership_xmlrpc() {
    let (mock, tmp, config) = setup_isolated_env().await;
    let first = xmlrpc_one_att(1, 43, "first", b"a");
    let other = xmlrpc_one_att(2, 7, "other", b"b");
    let missing = other.replace(
        "<member><name>bug_id</name><value><int>7</int></value></member>",
        "",
    );
    for (id, key, entries) in [
        (42, 7, String::new()),
        (43, 43, first + &other),
        (44, 44, xmlrpc_one_att(3, 44, "before", b"c") + &missing),
        (45, 45, String::new()),
    ] {
        Mock::given(wiremock::matchers::body_string_contains(format!(
            "<int>{id}</int>"
        )))
        .and(wiremock::matchers::body_string_contains("<name>ids</name>"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(xmlrpc_bug_attachments_response(key, &entries)),
        )
        .mount(&mock)
        .await;
    }
    check_ownership_batch(&config, tmp.path(), crate::types::ApiMode::XmlRpc).await;
    for req in mock.received_requests().await.unwrap() {
        assert!(!String::from_utf8_lossy(&req.body).contains("<name>attachment_ids</name>"));
    }
}

async fn check_ownership_batch(
    config: &std::path::Path,
    out: &std::path::Path,
    api: crate::types::ApiMode,
) {
    let mut bug_ids = vec![42, 43, 44, 45];
    if api == crate::types::ApiMode::Rest {
        bug_ids.push(46);
    }
    let action = AttachmentAction::Download {
        ids: vec![],
        bug_ids,
        out: None,
        out_dir: out.to_string_lossy().into_owned(),
        ignore_obsolete: true,
    };
    let ctx = crate::commands::runtime::invocation::CommandContext::new(
        None,
        OutputFormat::Json,
        Some(api),
    )
    .with_config_path_override(Some(config.to_path_buf()));
    let mut io = crate::test_helpers::CapturedIo::new();
    let err = crate::commands::attachment::execute(&action, &ctx, &mut io.writers())
        .await
        .unwrap_err();
    assert_eq!(err.exit_code(), 11);
    let data = crate::test_helpers::json_envelope_data(io.out_str());
    let rows = &data["bug_results"];
    for (i, reason) in ["bug not found: 42", "bug 7 when bug 43", "has no bug_id"]
        .iter()
        .enumerate()
    {
        assert_eq!(rows[i]["bug_id"], i + 42);
        assert_eq!(rows[i]["status"], "error", "{rows}");
        assert!(rows[i].get("files").is_none());
        assert!(
            rows[i]["error"].as_str().unwrap().contains(reason),
            "{rows}"
        );
    }
    assert_eq!(rows[3]["status"], "ok");
    assert_eq!(data["summary"]["failed"], 3);
    for dir in ["7", "42", "43", "44", "45"] {
        assert!(!out.join(dir).exists());
    }
}
