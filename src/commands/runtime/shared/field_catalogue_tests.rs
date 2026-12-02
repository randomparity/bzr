#![expect(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::client::test_helpers::test_client;
use crate::commands::runtime::invocation::CommandContext;
use crate::test_helpers::write_config_to;
use crate::types::output::OutputFormat;

use super::{validate_bug_fields, BugzillaClient};

fn keys(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|v| (*v).to_string()).collect()
}

/// Config naming the same server as [`test_client`], so the cache lookup and
/// the persist target line up with the client's resolved server name.
fn write_config(tmp: &tempfile::TempDir, url: &str, extra: &str) -> PathBuf {
    write_config_to(
        tmp,
        &format!(
            "default_server = \"test\"\n\n[servers.test]\nurl = \"{url}\"\napi_key = \"test-key\"\n{extra}\n"
        ),
    )
}

fn ctx_for(config_path: &Path) -> CommandContext {
    CommandContext::new(Some("test"), OutputFormat::Json, None)
        .with_config_path_override(Some(config_path.to_path_buf()))
}

fn cached_names(config_path: &Path) -> Option<Vec<String>> {
    crate::config::Config::load_at(Some(config_path))
        .unwrap()
        .servers
        .get("test")
        .unwrap()
        .bug_field_names
        .clone()
}

async fn mount_catalogue(server: &MockServer, names: &[&str], expected_calls: u64) {
    let fields: Vec<serde_json::Value> = names
        .iter()
        .map(|n| serde_json::json!({"name": n}))
        .collect();
    Mock::given(method("GET"))
        .and(path("/rest/field/bug"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "fields": fields
        })))
        .expect(expected_calls)
        .mount(server)
        .await;
}

async fn setup(
    names: &[&str],
    expected_calls: u64,
) -> (MockServer, tempfile::TempDir, BugzillaClient) {
    let server = MockServer::start().await;
    mount_catalogue(&server, names, expected_calls).await;
    let tmp = tempfile::TempDir::new().unwrap();
    let client = test_client(&server.uri());
    (server, tmp, client)
}

#[tokio::test]
async fn empty_key_set_never_probes() {
    let (server, tmp, client) = setup(&["whiteboard"], 0).await;
    let config_path = write_config(&tmp, &server.uri(), "");
    validate_bug_fields(&client, &ctx_for(&config_path), &BTreeSet::new())
        .await
        .expect("no keys means no work");
}

#[tokio::test]
async fn declared_key_is_accepted_and_the_names_are_persisted() {
    let (server, tmp, client) = setup(&["whiteboard", "cf_release"], 1).await;
    let config_path = write_config(&tmp, &server.uri(), "");

    validate_bug_fields(&client, &ctx_for(&config_path), &keys(&["cf_release"]))
        .await
        .expect("declared key is accepted");

    assert_eq!(
        cached_names(&config_path),
        Some(vec!["cf_release".to_string(), "whiteboard".to_string()]),
        "a successful probe caches the sorted names"
    );
}

#[tokio::test]
async fn undeclared_key_is_refused_at_exit_seven() {
    let (server, tmp, client) = setup(&["whiteboard"], 1).await;
    let config_path = write_config(&tmp, &server.uri(), "");

    let err = validate_bug_fields(&client, &ctx_for(&config_path), &keys(&["cf_relase"]))
        .await
        .unwrap_err();

    assert_eq!(err.exit_code(), 7);
    let message = err.to_string();
    assert!(message.contains("cf_relase"), "names the field: {message}");
    assert!(
        message.contains("bzr field list"),
        "points at discovery: {message}"
    );
}

#[test]
fn accepted_bug_fields_marks_each_source() {
    // `status_whiteboard` is a catalogue-only internal column name; `whiteboard`
    // is a REST name bzr models that the catalogue does not declare; `keywords`
    // is in both. The duplicate proves the union deduplicates.
    let declared = vec![
        "status_whiteboard".to_string(),
        "keywords".to_string(),
        "status_whiteboard".to_string(),
    ];
    let rows = super::accepted_bug_fields_from(&declared);

    let find = |name: &str| {
        rows.iter()
            .filter(|row| row.name == name)
            .collect::<Vec<_>>()
    };

    let sw = find("status_whiteboard");
    assert_eq!(sw.len(), 1, "a duplicate in `declared` must yield one row");
    assert_eq!(sw[0].source, crate::types::FieldNameSource::Server);

    let wb = find("whiteboard");
    assert_eq!(wb.len(), 1);
    assert_eq!(wb[0].source, crate::types::FieldNameSource::Bzr);

    let kw = find("keywords");
    assert_eq!(kw.len(), 1);
    assert_eq!(kw[0].source, crate::types::FieldNameSource::Both);

    let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted, "rows must be sorted by name");
}

#[test]
fn accepted_bug_fields_with_empty_catalogue_is_bug_fields_only() {
    let rows = super::accepted_bug_fields_from(&[]);
    assert_eq!(rows.len(), crate::types::bug::BUG_FIELDS.len());
    assert!(rows
        .iter()
        .all(|row| row.source == crate::types::FieldNameSource::Bzr));
}

/// Acceptance criterion 2 of issue #718, executable: every name the listing
/// emits is a name the validator accepts. The oracle discriminates — a row
/// backed by neither source makes `validate_bug_fields` return
/// `InputValidation`, and the `expect` below fails naming the exact key.
///
/// `expected_calls` is 2: the listing probes once (it always does, never
/// reading the cache), and the validator probes once more because the listed
/// set contains catalogue-only names that are not `is_bzr_known_bug_field` and
/// the fresh config carries no cached names.
#[tokio::test]
async fn everything_listed_is_accepted() {
    let declared_names = ["status_whiteboard", "short_desc", "keywords", "cf_example"];
    let (server, tmp, client) = setup(&declared_names, 2).await;
    let config_path = write_config(&tmp, &server.uri(), "");

    let declared: Vec<String> = declared_names.iter().map(|n| (*n).to_string()).collect();
    // Drive the real entry point, which fetches the catalogue itself — the
    // same `bug_field_names` the validator probes with. Feeding both sides a
    // hand-built array would prove only that the pure union is consistent
    // with itself.
    let listed: BTreeSet<String> = super::accepted_bug_fields(&client)
        .await
        .expect("the listing fetches the catalogue")
        .into_iter()
        .map(|row| row.name)
        .collect();
    // The union is strictly wider than either source alone, so this is
    // exercising the union rather than a degenerate case.
    assert!(listed.len() > crate::types::bug::BUG_FIELDS.len());
    assert!(listed.len() > declared.len());

    validate_bug_fields(&client, &ctx_for(&config_path), &listed)
        .await
        .expect("every listed field name must be accepted by the --field validator");
}

/// A key already in the cached list is answered without a request. The mock
/// asserts zero calls, so a regression that always probes fails here.
#[tokio::test]
async fn cached_names_answer_without_a_probe() {
    let (server, tmp, client) = setup(&["whiteboard"], 0).await;
    let uri = server.uri();
    let config_path = write_config(
        &tmp,
        &uri,
        &format!(
            "bug_field_names = [\"cf_release\", \"whiteboard\"]\nbug_field_names_url = \"{uri}\""
        ),
    );

    validate_bug_fields(&client, &ctx_for(&config_path), &keys(&["cf_release"]))
        .await
        .expect("cache hit is accepted");
}

/// The cache is a fast path, never an authority: a key it does not list forces
/// a fresh probe, so a field added on the server since the list was written is
/// accepted rather than wrongly rejected.
#[tokio::test]
async fn cache_miss_reprobes_and_accepts_a_newly_declared_field() {
    let (server, tmp, client) = setup(&["whiteboard", "cf_new"], 1).await;
    let uri = server.uri();
    let config_path = write_config(
        &tmp,
        &uri,
        &format!("bug_field_names = [\"whiteboard\"]\nbug_field_names_url = \"{uri}\""),
    );

    validate_bug_fields(&client, &ctx_for(&config_path), &keys(&["cf_new"]))
        .await
        .expect("a stale cache must not reject a declared field");

    assert_eq!(
        cached_names(&config_path),
        Some(vec!["cf_new".to_string(), "whiteboard".to_string()]),
        "the refreshed list replaces the stale one"
    );
}

/// A probe failure is not an absent field. The write is refused, the message
/// names the catalogue probe, and it never claims the server lacks the field.
#[tokio::test]
async fn probe_failure_refuses_the_write_with_its_own_diagnostic() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/field/bug"))
        .respond_with(ResponseTemplate::new(503).set_body_string("upstream unavailable"))
        .mount(&server)
        .await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(&tmp, &server.uri(), "");
    let client = test_client(&server.uri());

    let err = validate_bug_fields(&client, &ctx_for(&config_path), &keys(&["cf_release"]))
        .await
        .unwrap_err();

    let message = err.to_string();
    assert!(
        message.contains("bug field catalogue was not retrieved"),
        "names the probe: {message}"
    );
    assert!(
        message.contains("no changes were sent"),
        "states the write was refused: {message}"
    );
    assert!(
        !message.contains("does not declare"),
        "must not read as an absent field: {message}"
    );
    assert_ne!(
        err.exit_code(),
        7,
        "a probe failure is distinguishable from an undeclared field"
    );
    assert_eq!(
        cached_names(&config_path),
        None,
        "a failed probe caches nothing"
    );
}

/// An inline `--server-url` invocation has no config entry. Validation must
/// still run and still refuse an undeclared key; persistence is the no-op.
#[tokio::test]
async fn server_absent_from_config_validates_without_persisting() {
    let (server, tmp, client) = setup(&["whiteboard"], 1).await;
    let config_path = write_config_to(
        &tmp,
        &format!(
            "default_server = \"other\"\n\n[servers.other]\nurl = \"{0}\"\n\
             bug_field_names = [\"cf_other\"]\nbug_field_names_url = \"{0}\"\n",
            server.uri()
        ),
    );

    let err = validate_bug_fields(&client, &ctx_for(&config_path), &keys(&["cf_other"]))
        .await
        .unwrap_err();
    assert_eq!(err.exit_code(), 7);

    let config = crate::config::Config::load_at(Some(&config_path)).unwrap();
    assert!(
        !config.servers.contains_key("test"),
        "an absent server is not resurrected by the persist"
    );
    assert_eq!(
        config.servers["other"].bug_field_names,
        Some(vec!["cf_other".to_owned()])
    );
    assert_eq!(
        config.servers["other"].bug_field_names_url.as_deref(),
        Some(server.uri().as_str())
    );
}

/// Bugzilla's catalogue calls the whiteboard `status_whiteboard`, but
/// `Bug.update` takes `whiteboard`. A REST name bzr already models is accepted
/// without a probe, so the alias gap never reaches the user — this is the case
/// the python-bugzilla comparison drives.
#[tokio::test]
async fn a_rest_name_bzr_models_is_accepted_without_a_probe() {
    let (server, tmp, client) = setup(&["status_whiteboard"], 0).await;
    let config_path = write_config(&tmp, &server.uri(), "");

    validate_bug_fields(&client, &ctx_for(&config_path), &keys(&["whiteboard"]))
        .await
        .expect("a REST name bzr models needs no catalogue round trip");
}

/// A mixed key set still probes once, for the keys bzr does not model.
#[tokio::test]
async fn a_mixed_key_set_probes_only_for_the_unknown_keys() {
    let (server, tmp, client) = setup(&["status_whiteboard", "cf_release"], 1).await;
    let config_path = write_config(&tmp, &server.uri(), "");

    validate_bug_fields(
        &client,
        &ctx_for(&config_path),
        &keys(&["whiteboard", "cf_release"]),
    )
    .await
    .expect("both keys are acceptable");
}

/// The cache has no role in the answer, so a config it cannot write must not
/// turn an otherwise valid write into an error.
#[tokio::test]
async fn an_unwritable_config_does_not_fail_the_validation() {
    let (server, tmp, client) = setup(&["cf_release"], 1).await;
    let config_path = write_config(&tmp, &server.uri(), "");
    let lock_path = config_path.with_file_name("config.lock");
    std::fs::create_dir(lock_path).expect("block the config lock file with a directory");
    let result = validate_bug_fields(&client, &ctx_for(&config_path), &keys(&["cf_release"])).await;

    assert!(
        result.is_ok(),
        "a failed cache write must not fail the validation: {result:?}"
    );
    assert_eq!(
        cached_names(&config_path),
        None,
        "the write really did fail, so the assertion above is not vacuous"
    );
}

/// A cache written against a different host must not answer for this one.
/// Re-pointing a server name at another Bugzilla would otherwise let the old
/// host's catalogue wave through a key the new host does not declare, and that
/// key reaches the wire to be silently ignored -- the exact failure this
/// validation exists to prevent. Follows `server_extensions_url` (ADR 0052).
#[tokio::test]
async fn a_cache_probed_from_another_url_is_ignored() {
    let (server, tmp, client) = setup(&["cf_release"], 1).await;
    let config_path = write_config(
        &tmp,
        &server.uri(),
        "bug_field_names = [\"cf_stale\"]\nbug_field_names_url = \"https://elsewhere.test\"",
    );

    let err = validate_bug_fields(&client, &ctx_for(&config_path), &keys(&["cf_stale"]))
        .await
        .unwrap_err();
    assert_eq!(
        err.exit_code(),
        7,
        "a stale-host cache must not accept: {err:?}"
    );

    assert_eq!(
        cached_names(&config_path),
        Some(vec!["cf_release".to_string()]),
        "the re-probe replaces the other host's list"
    );
}

/// A list with no recorded URL predates the binding and cannot be trusted.
#[tokio::test]
async fn a_cache_without_a_recorded_url_is_ignored() {
    let (server, tmp, client) = setup(&["cf_release"], 1).await;
    let config_path = write_config(&tmp, &server.uri(), "bug_field_names = [\"cf_stale\"]");

    let err = validate_bug_fields(&client, &ctx_for(&config_path), &keys(&["cf_stale"]))
        .await
        .unwrap_err();
    assert_eq!(err.exit_code(), 7, "got {err:?}");
}

#[tokio::test]
async fn connected_cache_ignores_a_repointed_profiles_own_field_names() {
    let (_mock, tmp, client) = setup(&["cf_original"], 1).await;
    let replacement = "https://replacement.example.test";
    let config_path = write_config(
        &tmp,
        replacement,
        &format!("bug_field_names = [\"cf_replacement\"]\nbug_field_names_url = \"{replacement}\""),
    );
    let err = validate_bug_fields(&client, &ctx_for(&config_path), &keys(&["cf_replacement"]))
        .await
        .unwrap_err();
    assert_eq!(err.exit_code(), 7);
    assert_eq!(
        cached_names(&config_path),
        Some(vec!["cf_replacement".to_owned()])
    );
}

#[tokio::test]
async fn connected_cache_skips_a_field_write_after_repoint_during_probe() {
    const REPLACEMENT: &str = r#"# Operator's profile update
default_server = "test"
[servers.test]
url = "https://replacement.example.test"
bug_field_names = ["cf_replacement"]
bug_field_names_url = "https://replacement.example.test"
"#;
    let mock = MockServer::start().await;
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config(&tmp, &mock.uri(), "");
    let client = test_client(&mock.uri());
    let path_during_probe = config_path.clone();
    Mock::given(method("GET"))
        .and(path("/rest/field/bug"))
        .respond_with(move |_: &wiremock::Request| {
            std::fs::write(&path_during_probe, REPLACEMENT).unwrap();
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"fields":[{"name":"cf_original"}]}))
        })
        .expect(1)
        .mount(&mock)
        .await;
    validate_bug_fields(&client, &ctx_for(&config_path), &keys(&["cf_original"]))
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&config_path).unwrap(), REPLACEMENT);
}

#[tokio::test]
async fn connected_cache_distinguishes_a_named_profile_from_an_inline_connection() {
    use crate::commands::runtime::invocation::{InlineServer, InlineTlsOptions};
    use crate::commands::runtime::shared::connect_and_configure;

    let mock = MockServer::start().await;
    let url = mock.uri();
    let tmp = tempfile::TempDir::new().unwrap();
    let config_path = write_config_to(
        &tmp,
        &format!(
            "default_server = \"(inline)\"\n[servers.\"(inline)\"]\n\
        url = \"{url}/\"\napi_mode = \"rest\"\n\
        bug_field_names = [\"cf_named\"]\nbug_field_names_url = \"{url}/\"\n"
        ),
    );
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"version":"5.2"})),
        )
        .mount(&mock)
        .await;
    mount_catalogue(&mock, &["cf_live"], 1).await;
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_config_path_override(Some(config_path.clone()));
    let client = connect_and_configure(&ctx).await.unwrap();
    validate_bug_fields(&client, &ctx, &keys(&["cf_named"]))
        .await
        .unwrap();

    let ctx = ctx.with_inline_server(Some(InlineServer {
        url,
        api_key_env: None,
        email: None,
        tls: InlineTlsOptions::default(),
    }));
    let client = connect_and_configure(&ctx).await.unwrap();
    let error = validate_bug_fields(&client, &ctx, &keys(&["cf_named"]))
        .await
        .unwrap_err();
    assert_eq!(error.exit_code(), 7);
    assert_eq!(
        crate::test_helpers::load_config_at(&config_path).servers["(inline)"].bug_field_names,
        Some(vec!["cf_named".to_owned()])
    );
}

#[test]
fn repeated_cache_write_preserves_field_config_bytes() {
    let tmp = tempfile::TempDir::new().unwrap();
    let url = "https://example.test";
    let client = test_client(url);
    let names = ["cf_release".to_owned()];
    let config = format!(
        "# operators keep comments here\n[servers.test]\nurl = '{url}/'\n\
         bug_field_names_url = '{url}/'\nbug_field_names = ['cf_release']\n"
    );
    let path = write_config_to(&tmp, &config);
    super::persist_names(Some(&path), &client, &names);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), config);

    for stale in [
        config.replace(
            "bug_field_names_url = 'https://example.test/'",
            "bug_field_names_url = 'https://example.test'",
        ),
        config.replace("['cf_release']", "[]"),
    ] {
        std::fs::write(&path, stale).unwrap();
        super::persist_names(Some(&path), &client, &names);
        let saved = &crate::test_helpers::load_config_at(&path).servers["test"];
        assert_eq!(
            saved.bug_field_names_url.as_deref(),
            Some(saved.url.as_str())
        );
        assert_eq!(saved.bug_field_names.as_deref(), Some(names.as_slice()));
    }
}
