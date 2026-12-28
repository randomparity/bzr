#![expect(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use clap::CommandFactory as _;
use serde_json::{json, Value};
use wiremock::matchers::{method, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::{CommandSchemas, COMMAND_SCHEMAS};
use crate::commands::schema::tests::{assert_accepts, property_names, schema_accepts, schema_for};
use crate::commands::schema::SCHEMAS;
use crate::test_helpers::{json_envelope_data, run_cli_at};
use crate::types::OutputFormat;

/// `(command path, clap definition)` of each command that runs.
fn leaves(command: &clap::Command, path: &str) -> Vec<(String, clap::Command)> {
    command
        .get_subcommands()
        .flat_map(|sub| {
            let path = format!("{path} {}", sub.get_name()).trim().to_owned();
            if sub.has_subcommands() {
                leaves(sub, &path)
            } else {
                vec![(path, sub.clone())]
            }
        })
        .collect()
}

fn command_tree() -> Vec<(String, clap::Command)> {
    let mut tree = leaves(&crate::cli::Cli::command(), "");
    tree.sort_by(|a, b| a.0.cmp(&b.0));
    tree
}

fn roles(entry: &CommandSchemas) -> [(&'static str, super::Names); 4] {
    [
        ("input", entry.input),
        ("output", entry.output),
        ("dry_run", entry.dry_run),
        ("progress", entry.progress),
    ]
}

// ── Structure ────────────────────────────────────────────────────────

#[test]
fn mapping_has_exactly_the_commands_that_run() {
    let tree: Vec<_> = command_tree().into_iter().map(|(path, _)| path).collect();
    let mapped: Vec<_> = COMMAND_SCHEMAS.iter().map(|entry| entry.command).collect();
    assert_eq!(mapped, tree);
}

#[test]
fn mapping_references_every_schema_and_no_other() {
    // Envelope and error are global. Query-snapshot describes the positional file,
    // checked separately from the stdout count and --from-json contracts.
    let shared = BTreeSet::from([
        "bug-update-receipt-header",
        "bug-update-record",
        "collision-evidence",
        "envelope",
        "error",
        "query-snapshot",
    ]);
    let registered: BTreeSet<_> = SCHEMAS.iter().map(|(name, _)| *name).collect();
    let referenced: BTreeSet<_> = COMMAND_SCHEMAS
        .iter()
        .flat_map(roles)
        .flat_map(|(_, names)| names.iter().copied())
        .collect();
    assert!(referenced.is_disjoint(&shared));
    assert_eq!(&referenced | &shared, registered);
}

#[test]
fn mapping_explains_output_without_a_schema() {
    let noted: Vec<_> = COMMAND_SCHEMAS
        .iter()
        .filter(|entry| entry.note.is_some())
        .map(|entry| entry.command)
        .collect();
    assert_eq!(noted, ["completion", "schema"]);
    for entry in COMMAND_SCHEMAS.iter() {
        assert!(
            !entry.output.is_empty() || entry.note.is_some(),
            "{} has neither an output schema nor a note",
            entry.command
        );
        for (role, names) in roles(entry) {
            let unique: BTreeSet<_> = names.iter().collect();
            assert_eq!(unique.len(), names.len(), "{} {role}", entry.command);
        }
    }
}

#[test]
fn mapping_roles_match_the_command_options() {
    let previews: Vec<_> = crate::commands::runtime::invocation::capabilities::DRY_RUN_COMMANDS
        .split(", ")
        .collect();
    for ((path, definition), entry) in command_tree().iter().zip(COMMAND_SCHEMAS.iter()) {
        let takes_json = definition
            .get_arguments()
            .any(|arg| arg.get_long() == Some("from-json"));
        let input = format!("{}-input", path.replace(' ', "-"));
        let expected: &[&str] = if takes_json { &[&input] } else { &[] };
        assert_eq!(entry.input, expected, "{path}");

        let has_preview = previews.iter().any(|listed| {
            path == listed
                || path
                    .strip_prefix(listed)
                    .is_some_and(|rest| rest.starts_with(' '))
        });
        assert_eq!(!entry.dry_run.is_empty(), has_preview, "{path}");
    }
}

// ── Real input and output ────────────────────────────────────────────

fn bug(id: u64, depends_on: &[u64]) -> Value {
    json!({
        "id": id, "summary": "s", "status": "NEW", "resolution": "", "product": "P",
        "component": "C", "version": "1", "assigned_to": "a@example.com",
        "last_change_time": "2026-01-01T00:00:00Z", "target_milestone": "---",
        "blocks": [], "depends_on": depends_on,
    })
}

async fn mount_search_pages(server: &MockServer) {
    // `--paginate` stops at the first empty page.
    Mock::given(path_regex("/rest/bug$"))
        .and(|request: &wiremock::Request| {
            request
                .url
                .query_pairs()
                .any(|(key, value)| key == "offset" && value != "0")
        })
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"bugs": []})))
        .mount(server)
        .await;
    Mock::given(path_regex("/rest/bug$"))
        .and(wiremock::matchers::query_param(
            "f1",
            "requestees.login_name",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "bugs":[{"id":45,"flags":[{
                "id":12,"name":"review","setter":"b@example.com","requestee":"a@example.com",
                "status":"?","modification_date":"2026-01-01T00:00:00Z"
            }]}]
        })))
        .mount(server)
        .await;
}

/// A server on which bug 1 accepts every write. Bug 7, the one that `POST`
/// creates, refuses a comment. Bug 9 refuses every write. Bug 3 has more
/// relations than `bug links` follows.
async fn server() -> (MockServer, tempfile::TempDir, PathBuf) {
    let env = crate::test_helpers::setup_isolated_env().await;
    let attachment = json!({
        "id": 7, "bug_id": 1, "file_name": "a.txt", "summary": "a", "content_type": "text/plain",
        "size": 1, "data": "YQ==", "is_obsolete": 0, "is_patch": 0, "is_private": 0,
    });
    let component = json!({"id": 3, "name": "C", "description": "d", "is_active": true});
    let values = ["high", "RESOLVED", "VERIFIED", "CONFIRMED"].map(|name| json!({"name": name}));
    // `bug adjacency` rejects keys that it did not ask for.
    let mut strict = bug(1, &[]);
    strict.as_object_mut().unwrap().remove("component");
    let read = json!({
        "id": 1, "name": "a@example.com", "real_name": "A", "version": "5.2",
        "extensions": {"ExternalBugs": {}, "RedHat": {}},
        "bugs": [bug(1, &[2]), bug(2, &[])],
        "products": [{"id": 1, "name": "P", "description": "d", "components": [component]}],
        "classifications": [{"id": 1, "name": "K", "description": "d", "products": []}],
        "fields": [{"name": "priority", "values": values, "is_custom": false}],
        "users": [{"id": 1, "name": "a@example.com", "real_name": "A"}],
        "groups": [{"id": 1, "name": "g", "description": "d"}],
        "ids": [1],
    });
    let history = json!({"bugs": [{"id": 1, "history": [{
        "when": "2026-01-01T00:00:00Z", "who": "a@example.com",
        "changes": [{"field_name": "status", "removed": "NEW", "added": "ASSIGNED"}],
    }]}]});
    let comments = json!({"bugs": {"1": {"comments": [{
        "id": 5, "bug_id": 1, "text": "t", "creator": "a@example.com", "count": 1,
        "creation_time": "2026-01-01T00:00:00Z", "is_private": false, "tags": [],
    }]}}});
    let written = json!({"id": 7, "ids": [7], "bugs": [], "attachments": [], "users": [],
        "groups": [], "products": []});
    let refused = json!({"error": true, "code": 1, "message": "refused"});
    let xmlrpc = "<?xml version=\"1.0\"?><methodResponse><params><param><value><struct/></value>\
                  </param></params></methodResponse>";
    mount_search_pages(&env.0).await;
    // The first mock that matches answers, so the general ones come last.
    for (verb, path, status, body) in [
        ("POST", "/bug/[79]/comment$", 400, &refused),
        ("PUT", "/bug/9$", 400, &refused),
        ("POST", "/bug/9/attachment$", 400, &refused),
        ("PUT", "/bug/comment/5/tags$", 400, &refused),
        ("PUT", "/tags$", 200, &json!(["new"])),
        ("GET", "/comment/tags/", 200, &json!(["new"])),
        (
            "GET",
            "/bug/45/attachment$",
            200,
            &json!({"bugs":{"45":[]}}),
        ),
        ("GET", "/comment$", 200, &comments),
        ("GET", "/history$", 200, &history),
        (
            "GET",
            "/bug/1/attachment$",
            200,
            &json!({"bugs": {"1": [attachment]}}),
        ),
        (
            "GET",
            "/bug/attachment/7$",
            200,
            &json!({"attachments": {"7": attachment}}),
        ),
        (
            "GET",
            "/rest/bug/$",
            200,
            &json!({"bugs": [strict], "faults": []}),
        ),
        (
            "GET",
            "/bug/3$",
            200,
            &json!({"bugs": [bug(3, &(4..=1004).collect::<Vec<_>>())]}),
        ),
        (
            "GET",
            "/bug/55$",
            200,
            &json!({"bugs":[{"id":55,"last_change_time":"2026-01-01T00:00:00Z","priority":"high"}]}),
        ),
        ("GET", "/login$", 200, &json!({"token": "t"})),
        ("GET", "/logout$", 200, &json!({})),
        ("POST", "/rest/", 200, &written),
        ("PUT", "", 200, &written),
        ("GET", "", 200, &read),
    ] {
        Mock::given(method(verb))
            .and(path_regex(path))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .mount(&env.0)
            .await;
    }
    mount_candidates(&env.0).await;
    Mock::given(path_regex("/xmlrpc.cgi$"))
        .respond_with(ResponseTemplate::new(200).set_body_string(xmlrpc))
        .mount(&env.0)
        .await;
    env
}

async fn mount_candidates(server: &MockServer) {
    let candidates = "<methodResponse><params><param><value><struct>
        <member><name>bugs</name><value><array><data><value><struct>
        <member><name>id</name><value><int>1</int></value></member>
        <member><name>summary</name><value>Printer</value></member>
        <member><name>status</name><value>NEW</value></member>
        <member><name>resolution</name><value/></member>
        </struct></value></data></array></value></member>
        </struct></value></param></params></methodResponse>";
    Mock::given(path_regex("/xmlrpc.cgi$"))
        .and(wiremock::matchers::body_string_contains(
            "Bug.possible_duplicates",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_string(candidates))
        .mount(server)
        .await;
}

/// The record of the command that a line such as `bug list --count` runs.
fn entry_of(line: &str) -> &'static CommandSchemas {
    COMMAND_SCHEMAS
        .iter()
        .filter(|entry| format!("{line} ").starts_with(&format!("{} ", entry.command)))
        .max_by_key(|entry| entry.command.len())
        .unwrap()
}

/// `{dir}` is the test directory. Arguments cannot contain a space.
async fn run(config: &Path, dir: &Path, format: OutputFormat, line: &str) -> (String, String) {
    let line = line.replace("{dir}", dir.to_str().unwrap());
    let args: Vec<_> = std::iter::once("--yes").chain(line.split(' ')).collect();
    let (out, err, _) = run_cli_at(config, format, &args).await;
    (out, err)
}

const NEW_BUG: &str = "bug create --product P --component C --summary s --description d \
                       --version 1 --op-sys All --platform All";

/// `(schema, command line)`; together the lines print each associated output.
#[rustfmt::skip]
const OUTPUTS: &[(&str, &str)] = &[
    ("config-result", "config set-server extra --url https://extra.example --api-key-env CARGO_MANIFEST_DIR"),
    ("dry-run-result", "config update-server extra --email a@example.com --dry-run"),
    ("config-result", "config update-server extra --email a@example.com"),
    ("config-result", "config set-default test"),
    ("config-result", "config rename-server extra other"),
    ("config-result", "config remove-server other"),
    ("config", "config show"),
    ("config-import-result", "config import-bugzillarc --path {dir}/bugzillarc"),
    ("saved-result", "template save t --product P"),
    ("saved-result", "template update t --component C"),
    ("template-list", "template list"),
    ("template", "template show t"),
    ("saved-result", "template delete t"),
    ("saved-result", "query save q --product P"),
    ("saved-result", "query update q --component C"),
    ("query-list", "query list"),
    ("query", "query show q"),
    ("count-result", "query snapshot q {dir}/base.json"),
    ("query-comparison", "query compare q {dir}/base.json"),
    ("bug", "query run q"),
    ("count-result", "query run q --count"),
    ("saved-result", "query delete q"),
    ("command-schemas", "schema --commands"),
    ("command-schemas", "schema --for whoami"),
    ("field-alias", "field aliases"),
    ("field-name", "field list"),
    ("field-value", "field list priority"),
    ("skills-list", "skills list"),
    ("skills-install-preview", "skills install --agent codex --project {dir} --dry-run"),
    ("skills-install-result", "skills install --agent codex --project {dir}"),
    ("whoami", "whoami"),
    ("server-info", "server info"),
    ("server-capabilities", "server capabilities"),
    ("classification", "classification list"),
    ("classification", "classification view K"),
    ("product", "product list"),
    ("product", "product view P"),
    ("dry-run-result", "product create --name P --description d --dry-run"),
    ("action-result", "product create --name P --description d"),
    ("dry-run-result", "product update P --description d --dry-run"),
    ("action-result", "product update P --description d"),
    ("component", "component list --product P"),
    ("component", "component view P C"),
    ("dry-run-result", "component create --product P --name C --description d --default-assignee a@example.com --dry-run"),
    ("action-result", "component create --product P --name C --description d --default-assignee a@example.com"),
    ("component-update-dry-run-result", "component update --product P --component C --description d --dry-run"),
    ("component-update-result", "component update --product P --component C --description d"),
    ("user", "user search a"),
    ("dry-run-result", "user create --email a@example.com --dry-run"),
    ("action-result", "user create --email a@example.com"),
    ("dry-run-result", "user update a@example.com --real-name A --dry-run"),
    ("action-result", "user update a@example.com --real-name A"),
    ("group", "group view g"),
    ("user", "group list-users --group g"),
    ("dry-run-result", "group add-user --group g --user a@example.com --dry-run"),
    ("membership-result", "group add-user --group g --user a@example.com"),
    ("dry-run-result", "group remove-user --group g --user a@example.com --dry-run"),
    ("membership-result", "group remove-user --group g --user a@example.com"),
    ("dry-run-result", "group create --name g --description d --dry-run"),
    ("action-result", "group create --name g --description d"),
    ("dry-run-result", "group update g --description d --dry-run"),
    ("action-result", "group update g --description d"),
    ("comment", "comment list 1"),
    ("dry-run-result", "comment add 1 --body text --dry-run"),
    ("action-result", "comment add 1 --body text"),
    ("dry-run-result", "comment tag 7 --add new --dry-run"),
    ("tag-result", "comment tag 7 --add new"),
    ("search-result", "comment search-tags new"),
    ("attachment", "attachment list 1"),
    ("attachment", "attachment view 7"),
    ("download-result", "attachment download 7 --out {dir}/a.txt"),
    ("attachment-download-batch-result", "attachment download --bug 1 --out-dir {dir}"),
    ("dry-run-result", "attachment upload 1 {dir}/file.txt --dry-run"),
    ("upload-result", "attachment upload 1 {dir}/file.txt"),
    ("attachment-upload-batch-result", "attachment upload 1 9 {dir}/file.txt"),
    ("dry-run-result", "attachment update 7 --obsolete --dry-run"),
    ("action-result", "attachment update 7 --obsolete"),
    ("bug", "bug list --product P"),
    ("count-result", "bug list --product P --count"),
    ("bug", "bug search s"),
    ("count-result", "bug search s --count"),
    ("bug", "bug my"),
    ("flag-request", "bug requests"),
    ("count-result", "bug my --count"),
    ("bug", "bug view 1"),
    ("multi-bug-view", "bug view 1 1"),
    ("bug-web-url", "bug view 1 --web"),
    ("bug-adjacency", "bug adjacency 1"),
    ("bug-blockers", "bug blockers 1"),
    ("history", "bug history 1"),
    ("bug-link", "bug links 1"),
    ("duplicate-candidate", "bug possible-duplicates --summary printer"),
    ("dry-run-result", "bug clone 1 --dry-run"),
    ("action-result", "bug clone 1 --no-comment"),
    ("compound-create-result", "bug clone 1"),
    ("dry-run-result", "{new-bug} --dry-run"),
    ("action-result", "{new-bug}"),
    ("compound-create-result", "{new-bug} --with-comment text"),
    ("batch-bug-dry-run-result", "bug create --from-json {dir}/new.json --dry-run"),
    ("batch-create-result", "bug create --from-json {dir}/new.json"),
    ("bug-undo-result", "bug undo {dir}/undo.jsonl --dry-run"),
    ("bug-undo-result", "bug undo {dir}/undo.jsonl"),
    ("dry-run-result", "bug update 1 --priority high --dry-run"),
    ("action-result", "bug update 1 --priority high"),
    ("batch-result", "bug update 1 9 --priority high"),
    ("compound-update-result", "bug update 1 --comment text --comment-tag new"),
    ("batch-bug-dry-run-result", "bug update --from-json {dir}/changes.json --dry-run"),
    ("dry-run-result", "bug resolve 1 --as FIXED --dry-run"),
    ("action-result", "bug resolve 1 --as FIXED"),
    ("batch-result", "bug resolve 1 9 --as FIXED"),
    ("dry-run-result", "bug close 1 --dry-run"),
    ("action-result", "bug close 1"),
    ("batch-result", "bug close 1 9"),
    ("dry-run-result", "bug reopen 1 --dry-run"),
    ("action-result", "bug reopen 1"),
    ("batch-result", "bug reopen 1 9"),
    ("dry-run-result", "bug dup 1 2 --dry-run"),
    ("action-result", "bug dup 1 2"),
    ("dry-run-result", "bug tag 1 --add new --dry-run"),
    ("bug-tag-result", "bug tag 1 --add new"),
    ("dry-run-result", "bug external-bug add 1 --tracker 7 --external-id E --status NEW --description d --dry-run"),
    ("external-bug-result", "bug external-bug add 1 --tracker 7 --external-id E --status NEW --description d"),
    ("dry-run-result", "bug external-bug update 1 --tracker 7 --external-id E --status NEW --description d --dry-run"),
    ("external-bug-result", "bug external-bug update 1 --tracker 7 --external-id E --status NEW --description d"),
    ("dry-run-result", "bug external-bug remove 1 --tracker 7 --external-id E --dry-run"),
    ("external-bug-result", "bug external-bug remove 1 --tracker 7 --external-id E"),
    #[cfg(feature = "keyring")]
    ("config-result", "config migrate-to-keyring test --service schema-1384"),
    #[cfg(feature = "keyring")]
    ("config-result", "config set-keyring test --service schema-1384 --api-key-env CARGO_MANIFEST_DIR"),
    #[cfg(feature = "keyring")]
    ("config-result", "config unset-keyring test"),
    // Logout and login need a server without an API key.
    ("config-result", "config set-server login --url {url}"),
    ("auth-result", "auth login --email a@example.com --password p --server login"),
    ("auth-result", "auth logout --server login"),
];

/// Lines that print events of their own, with and without `--progress`.
const PROGRESS: &[&str] = &[
    "bug list --product P --paginate --progress ndjson",
    "bug search s --paginate --progress ndjson",
    "query run all --paginate --progress ndjson",
    "bug create --from-json {dir}/new.json --progress ndjson",
    "bug update --from-json {dir}/changes.json --progress ndjson",
    "bug my --limit 1",
    "bug links 3",
];

#[tokio::test]
async fn mapping_matches_emitted_output() {
    let (server, tmp, config) = server().await;
    let dir = tmp.path();
    let file = |name: &str, body: &str| std::fs::write(dir.join(name), body).unwrap();
    file("file.txt", "a");
    let undo = json!({"id":55,"outcome":"confirmed","receipt":{
        "last_change_time":"2026-01-01T00:00:00Z","changes":{"priority":{"added":"high","removed":"low"}}}});
    let header = json!({"version":1,"server":server.uri(),"ids":[55]});
    file("undo.jsonl", &format!("{header}\n{undo}\n"));
    file(
        "bugzillarc",
        "[DEFAULT]\nurl=https://imported.example\napi_key=k\n",
    );
    file(
        "new.json",
        r#"[{"product": "P", "component": "C", "summary": "s", "version": "1",
             "description": "d", "op_sys": "All", "platform": "All"}]"#,
    );
    file("changes.json", r#"[{"id": 1, "priority": "high"}]"#);
    #[cfg(feature = "keyring")]
    crate::credentials::keyring::install_test_store();

    let mut seen = BTreeSet::new();
    run(
        &config,
        dir,
        OutputFormat::Json,
        "query save all --product P",
    )
    .await;
    for line in PROGRESS {
        let (_, err) = run(&config, dir, OutputFormat::Ndjson, line).await;
        let events: Vec<Value> = err
            .lines()
            .filter_map(|event| serde_json::from_str(event).ok())
            .collect();
        assert!(!events.is_empty(), "{line} printed no event: {err}");
        for event in &events {
            assert_accepts("progress-event", event);
            assert_ne!(event["event"], "error", "{line}");
        }
        seen.insert((entry_of(line).command, "progress", "progress-event"));
    }

    for (schema, line) in OUTPUTS {
        let line = line
            .replace("{new-bug}", NEW_BUG)
            .replace("{url}", &server.uri());
        let (out, err) = run(&config, dir, OutputFormat::Json, &line).await;
        assert!(!out.is_empty(), "{line}: {err}");
        if line.starts_with("query snapshot ") {
            let file: Value =
                serde_json::from_slice(&std::fs::read(dir.join("base.json")).unwrap()).unwrap();
            assert_accepts("query-snapshot", &file);
        }
        let data = json_envelope_data(&out);
        // For an array, the schema describes one element.
        let items = data.as_array().cloned().unwrap_or_else(|| vec![data]);
        assert!(!items.is_empty(), "{line} printed no element");
        for item in &items {
            assert!(
                schema_accepts(schema, item),
                "{line}: {schema} rejected {item}"
            );
            // This schema is open and requires nothing, so check for a bug here.
            let is_bug = ["id", "product", "summary"]
                .iter()
                .all(|key| item.get(key).is_some());
            assert!(*schema != "bug" || is_bug, "{line}: {item}");
        }
        let role = if line.ends_with("--dry-run") {
            "dry_run"
        } else {
            "output"
        };
        seen.insert((entry_of(&line).command, role, *schema));
    }

    let expected: BTreeSet<_> = COMMAND_SCHEMAS
        .iter()
        // These commands need the keyring; the build without it cannot run them.
        .filter(|entry| cfg!(feature = "keyring") || !entry.command.ends_with("keyring"))
        .flat_map(|entry| roles(entry).map(|role| (entry.command, role)))
        .filter(|(_, (role, _))| *role != "input")
        .flat_map(|(command, (role, names))| names.iter().map(move |name| (command, role, *name)))
        .collect();
    assert_eq!(seen, expected);
}

/// A full payload for each command that accepts `--from-json`.
fn input_payloads() -> Vec<(&'static str, Value)> {
    vec![
        (
            "attachment update",
            json!({"id": 7, "summary": "s", "file_name": "a.txt",
            "content_type": "text/plain", "is_obsolete": false, "is_patch": false,
            "is_private": false, "flags": ["review+"]}),
        ),
        (
            "component create",
            json!({"product": "P", "name": "C", "description": "d",
            "default_assignee": "a@example.com"}),
        ),
        (
            "component update",
            json!({"product": "P", "component": "C", "description": "d",
            "default_assignee": "a@example.com", "is_active": true}),
        ),
        (
            "group create",
            json!({"name": "g", "description": "d", "is_active": true}),
        ),
        (
            "group update",
            json!({"group": "g", "description": "d", "is_active": true}),
        ),
        (
            "product create",
            json!({"name": "P", "description": "d", "version": "1",
            "is_open": true}),
        ),
        (
            "product update",
            json!({"name": "P", "description": "d", "default_milestone": "---",
            "is_open": true}),
        ),
        (
            "user create",
            json!({"email": "a@example.com", "login": "a", "full_name": "A",
            "password": "p"}),
        ),
        (
            "user update",
            json!({"user": "a@example.com", "email": "b@example.com",
            "real_name": "A", "disable_login": true, "login_denied_text": "t"}),
        ),
        (
            "bug create",
            json!([{"product": "P", "component": "C", "summary": "s"}]),
        ),
        ("bug update", json!([{"id": 1, "summary": "s"}])),
    ]
}

#[tokio::test]
async fn mapping_matches_accepted_input() {
    let (tmp, config) = crate::test_helpers::setup_empty_isolated_env();
    let file = tmp.path().join("payload.json");
    let mut seen = BTreeSet::new();
    for (command, payload) in input_payloads() {
        let entry = entry_of(command);
        let [schema] = entry.input else {
            panic!("{command}: expected one input schema");
        };
        assert_accepts(schema, &payload);
        // The payload has every declared key, and the parsers reject unknown keys, so
        // another command's schema does not fit. The bug schemas nest their
        // properties; the tests beside those parsers compare the keys.
        if let Some(object) = payload.as_object() {
            let keys: BTreeSet<_> = object.keys().map(String::as_str).collect();
            assert_eq!(keys, property_names(&schema_for(schema)), "{command}");
        }
        std::fs::write(&file, payload.to_string()).unwrap();
        let line = format!("{command} --from-json {} --dry-run", file.display());
        let args: Vec<_> = line.split(' ').collect();
        let (out, err, exit) = run_cli_at(&config, OutputFormat::Json, &args).await;
        assert_eq!(exit, 0, "{command}: {err}");
        assert_eq!(json_envelope_data(&out)["action"], "dry-run");
        seen.insert(entry.command);
    }
    let accepting = COMMAND_SCHEMAS
        .iter()
        .filter(|entry| !entry.input.is_empty());
    assert_eq!(seen, accepting.map(|entry| entry.command).collect());
}

// ── Interface ────────────────────────────────────────────────────────

/// Run `bzr schema <args>` with no config file.
async fn schema_cli(format: OutputFormat, args: &[&str]) -> (String, i32) {
    let (_tmp, config) = crate::test_helpers::setup_empty_isolated_env();
    let (out, _, exit) = run_cli_at(&config, format, &[&["schema"], args].concat()).await;
    assert!(!config.exists());
    (out, exit)
}

#[tokio::test]
async fn mapping_for_agrees_with_commands_in_each_format() {
    let (json_all, _) = schema_cli(OutputFormat::Json, &["--commands"]).await;
    let (lines_all, _) = schema_cli(OutputFormat::Ndjson, &["--commands"]).await;
    let (table_all, _) = schema_cli(OutputFormat::Table, &["--commands"]).await;
    let records = json_envelope_data(&json_all);
    assert_eq!(records.as_array().unwrap().len(), COMMAND_SCHEMAS.len());

    let (mut lines, mut table) = (String::new(), String::new());
    for (index, entry) in COMMAND_SCHEMAS.iter().enumerate() {
        let args = ["--for", entry.command];
        let (json_one, exit) = schema_cli(OutputFormat::Json, &args).await;
        assert_eq!(exit, 0);
        assert_eq!(json_envelope_data(&json_one), records[index]);
        lines += &schema_cli(OutputFormat::Ndjson, &args).await.0;
        table += &schema_cli(OutputFormat::Table, &args).await.0;
    }
    assert_eq!(lines, lines_all);
    assert_eq!(table, table_all);
}

#[tokio::test]
async fn mapping_record_and_table_show_each_role() {
    let args = ["--for", "bug update"];
    let (out, _) = schema_cli(OutputFormat::Json, &args).await;
    assert_eq!(
        json_envelope_data(&out),
        json!({
            "command": "bug update",
            "input": ["bug-update-input"],
            "output": ["action-result", "batch-result", "compound-update-result"],
            "dry_run": ["dry-run-result", "batch-bug-dry-run-result"],
            "progress": ["progress-event"],
            "note": null,
        })
    );
    let (out, _) = schema_cli(OutputFormat::Table, &args).await;
    assert_eq!(
        out,
        "bug update\n  input: bug-update-input\n  \
         output: action-result, batch-result, compound-update-result\n  \
         dry run: dry-run-result, batch-bug-dry-run-result\n  progress: progress-event\n"
    );
    let (out, _) = schema_cli(OutputFormat::Table, &["--for", "completion"]).await;
    assert_eq!(out, "completion\n  note: prints a shell script, not JSON\n");
}

#[test]
fn mapping_rejects_unknown_commands_and_groups() {
    for (name, expected) in [
        ("bug nope", "run `bzr schema --commands`"),
        ("bzr bug list", "run `bzr schema --commands`"),
        ("bu", "run `bzr schema --commands`"),
        ("", "run `bzr schema --commands`"),
        (
            "bug external-bug",
            "one of: bug external-bug add, bug external-bug remove",
        ),
    ] {
        let mut io = crate::test_helpers::CapturedIo::new();
        let error = super::write_for(name, OutputFormat::Json, &mut io.writers()).unwrap_err();
        assert_eq!(error.exit_code(), 7);
        assert!(error.to_string().contains(expected), "{name}: {error}");
        assert!(io.out_str().is_empty());
    }
}

#[test]
fn mapping_options_exclude_each_other() {
    use clap::Parser as _;
    for args in [
        &["--commands", "--for", "whoami"][..],
        &["--commands", "bug"],
        &["bug", "--for", "whoami"],
    ] {
        let error = crate::cli::Cli::try_parse_from([&["bzr", "schema"], args].concat())
            .err()
            .unwrap();
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::ArgumentConflict,
            "{args:?}"
        );
    }
}
