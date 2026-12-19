#![expect(clippy::unwrap_used)]

use wiremock::matchers::{method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::cli::{ClassificationAction, ProjectionArgs};
use crate::error::BzrError;
use crate::test_helpers::setup_isolated_env;
use crate::types::OutputFormat;

const DISABLED_NOTE: &str = "Note: only the default 'Unclassified' classification exists; this server likely has classifications disabled.";

fn list_with(projection: ProjectionArgs) -> ClassificationAction {
    ClassificationAction::List { projection }
}

fn view_with(name: &str, projection: ProjectionArgs) -> ClassificationAction {
    ClassificationAction::View {
        name: name.to_string(),
        projection,
    }
}

async fn mount_two_classifications(mock: &wiremock::MockServer) {
    Mock::given(method("GET"))
        .and(path("/rest/field/bug/classification"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "fields": [{"name": "classification", "values": [
                {"name": "Acme", "sort_key": 5},
                {"name": "Unclassified", "sort_key": 0}
            ]}]
        })))
        .mount(mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/classification/Acme"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "classifications": [{"id": 2, "name": "Acme", "description": "Acme group", "sort_key": 5,
                "products": [{"id": 9, "name": "W", "description": "w"}]}]
        })))
        .mount(mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/classification/Unclassified"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "classifications": [{"id": 1, "name": "Unclassified", "description": "Default", "sort_key": 0, "products": []}]
        })))
        .mount(mock)
        .await;
}

async fn mount_one_classification(mock: &wiremock::MockServer) {
    Mock::given(method("GET"))
        .and(path("/rest/classification/Unclassified"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "classifications": [{
                "id": 1,
                "name": "Unclassified",
                "description": "Not yet classified",
                "sort_key": 0,
                "products": []
            }]
        })))
        .mount(mock)
        .await;
}

async fn mount_classification_list_error(mock: &wiremock::MockServer, code: i64) {
    Mock::given(method("GET"))
        .and(path("/rest/field/bug/classification"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "error": true,
            "code": code,
            "message": "Classifications are disabled"
        })))
        .mount(mock)
        .await;
}

#[tokio::test]
async fn classification_view_returns_data() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/classification/Unclassified"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "classifications": [{
                "id": 1,
                "name": "Unclassified",
                "description": "Not yet classified",
                "products": []
            }]
        })))
        .mount(&mock)
        .await;

    let action = ClassificationAction::View {
        name: "Unclassified".to_string(),
        projection: ProjectionArgs::default(),
    };
    let mut __io_a1 = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __io_a1.writers(),
    )
    .await;
    let output = __io_a1.out_str().to_string();
    assert!(result.is_ok());
    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["name"], "Unclassified");
    assert_eq!(parsed["description"], "Not yet classified");
}

#[tokio::test]
async fn classification_view_http_500_returns_error() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (mock, _tmp, config_path) = setup_isolated_env().await;

    Mock::given(method("GET"))
        .and(path("/rest/classification/Missing"))
        .respond_with(ResponseTemplate::new(500).set_body_string("Internal Server Error"))
        .expect(1)
        .mount(&mock)
        .await;

    let action = ClassificationAction::View {
        name: "Missing".to_string(),
        projection: ProjectionArgs::default(),
    };
    let result = super::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(
        matches!(result.as_ref().map_err(BzrError::underlying), Err(BzrError::HttpStatus { status: 500, .. })),
        "expected the mounted plain-text HTTP 500 to surface as BzrError::HttpStatus, got: {result:?}"
    );
}

#[tokio::test]
async fn classification_list_returns_sorted_json() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/field/bug/classification"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "fields": [{"name": "classification", "values": [
                {"name": "Acme", "sort_key": 5},
                {"name": "Unclassified", "sort_key": 0}
            ]}]
        })))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/classification/Acme"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "classifications": [{"id": 2, "name": "Acme", "description": "Acme group", "sort_key": 5,
                "products": [{"id": 9, "name": "W", "description": "w"}]}]
        })))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/classification/Unclassified"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "classifications": [{"id": 1, "name": "Unclassified", "description": "Default", "sort_key": 0, "products": []}]
        })))
        .mount(&mock)
        .await;

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        &ClassificationAction::List {
            projection: ProjectionArgs::default(),
        },
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __io.writers(),
    )
    .await;
    assert!(result.is_ok(), "list should succeed: {result:?}");
    let parsed: serde_json::Value = crate::test_helpers::json_envelope_data(__io.out_str());
    assert_eq!(parsed.as_array().unwrap().len(), 2);
    assert_eq!(parsed[0]["name"], "Unclassified");
    assert_eq!(parsed[1]["name"], "Acme");
    assert_eq!(parsed[1]["products"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn classification_list_preserves_case_insensitive_unclassified_with_note() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    Mock::given(method("GET"))
        .and(path("/rest/field/bug/classification"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "fields": [{"name": "classification", "values": [{"name": "uNcLaSsIfIeD", "sort_key": 0}]}]
        })))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/classification/uNcLaSsIfIeD"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "classifications": [{"id": 1, "name": "uNcLaSsIfIeD", "description": "Default", "sort_key": 0, "products": []}]
        })))
        .mount(&mock)
        .await;

    let mut __io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        &ClassificationAction::List {
            projection: ProjectionArgs::default(),
        },
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __io.writers(),
    )
    .await;
    assert!(result.is_ok());
    assert!(__io.out_str().contains("uNcLaSsIfIeD"));
    assert_eq!(__io.err_str(), format!("{DISABLED_NOTE}\n"));
}

#[tokio::test]
async fn classification_list_api_900_writes_disabled_note_to_table_stdout() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_classification_list_error(&mock, 900).await;

    let mut io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        &list_with(ProjectionArgs::default()),
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;

    assert!(result.is_ok(), "list should degrade API 900: {result:?}");
    assert_eq!(io.out_str(), format!("{DISABLED_NOTE}\n"));
    assert!(io.err_str().is_empty());
}

#[tokio::test]
async fn classification_list_api_900_writes_empty_json_and_stderr_note() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_classification_list_error(&mock, 900).await;

    let mut io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        &list_with(ProjectionArgs::default()),
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;

    assert!(result.is_ok(), "list should degrade API 900: {result:?}");
    assert_eq!(
        crate::test_helpers::json_envelope_data(io.out_str()),
        serde_json::json!([])
    );
    assert_eq!(io.err_str(), format!("{DISABLED_NOTE}\n"));
}

#[tokio::test]
async fn classification_list_api_900_writes_no_ndjson_records_and_stderr_note() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_classification_list_error(&mock, 900).await;

    let mut io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        &list_with(ProjectionArgs::default()),
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            OutputFormat::Ndjson,
            None,
        )
        .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;

    assert!(result.is_ok(), "list should degrade API 900: {result:?}");
    assert!(io.out_str().is_empty(), "NDJSON must have zero records");
    assert_eq!(io.err_str(), format!("{DISABLED_NOTE}\n"));
}

#[tokio::test]
async fn classification_list_propagates_unrelated_api_error() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_classification_list_error(&mock, 901).await;

    let mut io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        &list_with(ProjectionArgs::default()),
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;

    assert!(matches!(
        result.as_ref().map_err(crate::error::BzrError::underlying),
        Err(crate::error::BzrError::Api { code: 901, .. })
    ));
    assert!(io.out_str().is_empty());
    assert!(io.err_str().is_empty());
}

#[tokio::test]
async fn classification_list_json_fields_projects_to_named_keys() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_two_classifications(&mock).await;

    let action = list_with(ProjectionArgs {
        fields: Some("name".into()),
        exclude_fields: None,
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;
    assert!(result.is_ok());
    let parsed = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(parsed[0]["name"], "Unclassified");
    assert_eq!(parsed[0].as_object().unwrap().len(), 1);
}

#[tokio::test]
async fn classification_list_ndjson_fields_projects_each_line() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_two_classifications(&mock).await;

    let action = list_with(ProjectionArgs {
        fields: Some("name".into()),
        exclude_fields: None,
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(
            None,
            OutputFormat::Ndjson,
            None,
        )
        .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;
    assert!(result.is_ok());
    assert_eq!(
        io.out_str().trim(),
        "{\"name\":\"Unclassified\"}\n{\"name\":\"Acme\"}"
    );
}

#[tokio::test]
async fn classification_list_json_unknown_field_exits_7() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let action = list_with(ProjectionArgs {
        fields: Some("nam".into()),
        exclude_fields: None,
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;
    assert_eq!(result.unwrap_err().exit_code(), 7);
    assert!(io.out_str().is_empty());
}

#[tokio::test]
async fn classification_list_table_fields_is_noop_with_warning() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_two_classifications(&mock).await;

    let action = list_with(ProjectionArgs {
        fields: Some("name".into()),
        exclude_fields: None,
    });
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;
    assert!(result.is_ok());
    assert!(io.out_str().contains("Acme"));
    assert!(io
        .err_str()
        .contains("--fields/--exclude-fields only affect"));
}

#[tokio::test]
async fn classification_view_json_fields_projects_to_named_keys() {
    let (mock, _tmp, config_path) = setup_isolated_env().await;
    mount_one_classification(&mock).await;

    let action = view_with(
        "Unclassified",
        ProjectionArgs {
            fields: Some("id".into()),
            exclude_fields: None,
        },
    );
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;
    assert!(result.is_ok());
    let parsed = crate::test_helpers::json_envelope_data(io.out_str());
    assert_eq!(parsed["id"], 1);
    assert_eq!(parsed.as_object().unwrap().len(), 1);
}

#[tokio::test]
async fn classification_view_json_unknown_field_exits_7() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let action = view_with(
        "Unclassified",
        ProjectionArgs {
            fields: Some("nam".into()),
            exclude_fields: None,
        },
    );
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        &action,
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Json, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut io.writers(),
    )
    .await;
    assert_eq!(result.unwrap_err().exit_code(), 7);
    assert!(io.out_str().is_empty());
}
