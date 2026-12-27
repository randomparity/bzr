#![expect(clippy::unwrap_used)]

use clap::Parser;
use serde_json::{json, Value};
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::cli::Cli;
use crate::error::DispatchError;
use crate::test_helpers::{
    json_envelope_data, setup_empty_isolated_env, setup_isolated_env, write_config_to, CapturedIo,
};
use crate::types::OutputFormat::{self, Json, Ndjson, Table};

const SEARCH: &str = "Bug.possible_duplicates";
const TEXT: &[&str] = &["--summary", "printer crash"];
const ID: &[&str] = &["--id", "10"];

fn row(id: i64, summary: &str, resolution: &str) -> String {
    format!(
        "<value><struct>
        <member><name>id</name><value><int>{id}</int></value></member>
        <member><name>summary</name><value><string>{summary}</string></value></member>
        <member><name>status</name><value><string>NEW</string></value></member>
        <member><name>resolution</name><value><string>{resolution}</string></value></member>
        </struct></value>"
    )
}

fn response(rows: &str) -> String {
    format!(
        "<methodResponse><params><param><value><struct>
        <member><name>bugs</name><value><array><data>{rows}</data></array></value></member>
        </struct></value></param></params></methodResponse>"
    )
}

fn fault(code: i64) -> String {
    format!(
        "<methodResponse><fault><value><struct>
        <member><name>faultCode</name><value><int>{code}</int></value></member>
        <member><name>faultString</name><value><string>Fault reason</string></value></member>
        </struct></value></fault></methodResponse>"
    )
}

async fn mount(server: &MockServer, rpc: &str, status: u16, body: impl Into<Vec<u8>>) {
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .and(body_string_contains(format!(
            "<methodName>{rpc}</methodName>"
        )))
        .respond_with(ResponseTemplate::new(status).set_body_raw(body.into(), "text/xml"))
        .mount(server)
        .await;
}

async fn lookup(
    config: &std::path::Path,
    format: OutputFormat,
    args: &[&str],
) -> (String, Result<(), DispatchError>) {
    let prefix = [
        "bzr",
        "--config",
        config.to_str().unwrap(),
        "bug",
        "possible-duplicates",
    ];
    let parsed = Cli::try_parse_from(prefix.into_iter().chain(args.iter().copied()));
    assert!(parsed.is_ok(), "{:?}", parsed.as_ref().err());
    let mut io = CapturedIo::new();
    let result =
        crate::dispatch_with_environment_server(&parsed.unwrap(), format, &mut io.writers(), None)
            .await;
    (io.out_str().to_owned(), result)
}

#[test]
fn requires_exactly_one_source() {
    let parse = |args: &[&str]| {
        Cli::try_parse_from(
            ["bzr", "bug", "possible-duplicates"]
                .into_iter()
                .chain(args.iter().copied()),
        )
    };
    assert!(parse(&["--summary", "123"]).is_ok());
    assert!(parse(ID).is_ok());
    assert!(parse(&[]).is_err());
    assert!(parse(&["--summary", "abc", "--id", "1"]).is_err());
    assert!(parse(&["--id", "0"]).is_err());
}

#[tokio::test]
async fn refuses_invalid_input_before_connecting() {
    let (_tmp, config) = setup_empty_isolated_env();
    for text in ["", "a bc", "!ab...", "éé", "ab¾", "ab①", "ab\u{8}cd", "  "] {
        let (out, result) = lookup(&config, Json, &["--summary", text]).await;
        let error = result.unwrap_err();
        assert_eq!(error.exit_code(), 7, "{text:?}");
        assert!(error.to_string().contains("not searchable"));
        assert!(out.is_empty());
    }
    for args in [
        &["--summary", "bad\u{7}text"][..],
        &["--summary", "abc", "--product", "  "],
        &["--summary", "abc", "--product", "p\u{1b}"],
        &["--id", "18446744073709551615"],
    ] {
        assert_eq!(
            lookup(&config, Json, args).await.1.unwrap_err().exit_code(),
            7
        );
    }
}

#[tokio::test]
async fn matches_by_id_in_server_order_with_cross_product_original() {
    let (server, _tmp, config) = setup_isolated_env().await;
    mount(
        &server,
        "Bug.get",
        200,
        response(&row(10, "Printer &amp; scanner", "")),
    )
    .await;
    let rows = row(32, "Visible original", "") + &row(10, "Printer", "") + &row(4, "Paper jam", "");
    mount(&server, SEARCH, 200, response(&rows)).await;
    let (out, result) = lookup(&config, Json, &["--id", "10", "--product", "A & B"]).await;
    result.unwrap();
    assert_eq!(
        json_envelope_data(&out),
        json!([
            {"id":32,"summary":"Visible original","status":"NEW","resolution":""},
            {"id":4,"summary":"Paper jam","status":"NEW","resolution":""}
        ])
    );
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    assert!(std::str::from_utf8(&requests[0].body)
        .unwrap()
        .contains("<int>10</int>"));
    let body = std::str::from_utf8(&requests[1].body).unwrap();
    assert!(body.contains("<name>Bugzilla_api_key</name>"));
    assert!(body.contains("<name>summary</name><value><string>Printer &amp; scanner</string>"));
    assert!(
        body.contains("<name>products</name><value><array><data><value><string>A &amp; B</string>")
    );
}

#[tokio::test]
async fn unicode_word_and_backspace_are_searchable_without_product() {
    let (server, _tmp, config) = setup_isolated_env().await;
    mount(&server, SEARCH, 200, response("")).await;
    for text in ["ab\u{301}", "プリン", "printer\u{8}offline", "a-b"] {
        let (out, result) = lookup(&config, Json, &["--summary", text]).await;
        result.unwrap();
        assert_eq!(json_envelope_data(&out), json!([]));
    }
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 4);
    let body = std::str::from_utf8(&requests[2].body).unwrap();
    assert!(!body.contains("<name>products</name>"));
    assert!(body.contains("<string>printer offline</string>"));
    let (out, result) = lookup(&config, Table, TEXT).await;
    result.unwrap();
    assert_eq!(out.trim(), "No candidates returned.");
    let (out, result) = lookup(&config, Ndjson, TEXT).await;
    result.unwrap();
    assert!(out.is_empty());
}

#[tokio::test]
async fn projection_preserves_machine_text_and_escapes_terminal_controls() {
    let (server, _tmp, config) = setup_isolated_env().await;
    let rows =
        row(32, "Before&#x202e;after", "FIXED").replace("NEW", "RESOLVED") + &row(44, "Other", "");
    mount(&server, SEARCH, 200, response(&rows)).await;
    let (out, result) = lookup(&config, Ndjson, TEXT).await;
    result.unwrap();
    let data: Vec<Value> = out
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(data.len(), 2);
    assert_eq!(
        data[0],
        json!({"id":32,"summary":"Before\u{202e}after","status":"RESOLVED","resolution":"FIXED"})
    );
    let (table, result) = lookup(&config, Table, TEXT).await;
    result.unwrap();
    for label in ["Candidate", "32", "Before", "after", "RESOLVED", "FIXED"] {
        assert!(table.contains(label), "{table}");
    }
    assert!(!table.contains('\u{202e}'));
}

#[tokio::test]
async fn preserves_character_data_in_source_and_candidate_strings() {
    let (server, _tmp, config) = setup_isolated_env().await;
    let summary = " Paper <![CDATA[jam]]> &amp; tray ";
    mount(&server, "Bug.get", 200, response(&row(10, summary, ""))).await;
    let original = row(7, summary, "");
    let bare = row(9, "other", "").replace("<string>other</string>", "<![CDATA[ A ]]> &amp; B ");
    mount(&server, SEARCH, 200, response(&(original + &bare))).await;
    let (out, result) = lookup(&config, Json, ID).await;
    result.unwrap();
    let data = json_envelope_data(&out);
    assert_eq!(data[0]["summary"], " Paper jam & tray ");
    assert_eq!(data[1]["summary"], " A  & B ");
    let requests = server.received_requests().await.unwrap();
    assert!(std::str::from_utf8(&requests[1].body)
        .unwrap()
        .contains("<string> Paper jam &amp; tray </string>"));
}

#[tokio::test]
async fn malformed_replies_cannot_report_empty_or_partial_candidates() {
    let valid = row(1, "Visible", "");
    let empty = response("");
    for reply in [
        empty.replace("bugs", "wrong"),
        empty.replace("bugs", " bugs "),
        empty.replace("<methodResponse>", "<methodResponse><other/>"),
        empty.replace("<array><data></data></array>", "<array/>"),
        empty.replace("<member>", "<member><name>other</name>"),
        empty.replace("</struct>", "<value>text</value></struct>"),
        empty.replace("</array>", "<data/></array>"),
        empty.replace("</value>", "<string/></value>"),
        empty.replace("</param>", "<value>text</value></param>"),
        format!("{empty}<other/>"),
        response(&valid.replace("Visible", "Vis<bad/>ible")) ,
        empty.replace("<array><data></data></array>", "<string/>"),
        empty.replace("<data>", "<data><struct/>"),
        empty.replace("</methodResponse>", ""),
        empty.replace("</struct>", "<member><name>bugs</name><value><array/></value></member></struct>"),
        empty.replace("</struct>", "<member><name>faults</name><value><array><data><value>fault</value></data></array></value></member></struct>"),
        empty.replace("</struct>", "<member><name>error</name><value><boolean>1</boolean></value></member></struct>"),
        response("<value><int>9</int></value>"),
        response(&row(0,"bad","")),
        response(&row(1,"","")),
        response(&valid.replace("NEW"," ")),
        response(&valid.replace("resolution","wrong")),
        response(&(valid.clone() + &row(2,"Other","").replace("resolution","oops"))),
    ] {
        let (server, _tmp, config) = setup_isolated_env().await;
        mount(&server, SEARCH, 200, reply.clone()).await;
        let (out, result) = lookup(&config, Json, TEXT).await;
        assert_eq!(result.unwrap_err().exit_code(), 4, "{reply}");
        assert!(out.is_empty());
    }
}

#[tokio::test]
async fn malformed_xml_diagnostics_omit_server_fields_on_both_reads() {
    for field in [
        "<int>field-marker</int>",
        "<double>field-marker</double>",
        "<field-marker/>",
    ] {
        for (rpc, args) in [("Bug.get", ID), (SEARCH, TEXT)] {
            let (server, _tmp, config) = setup_isolated_env().await;
            let record = row(10, "printer crash", "").replace("<int>10</int>", field);
            mount(&server, rpc, 200, response(&record)).await;
            let (out, result) = lookup(&config, Json, args).await;
            let error = result.unwrap_err();
            assert_eq!(error.exit_code(), 4);
            assert!(out.is_empty());
            assert!(
                !error.to_string().contains("field-marker"),
                "{rpc}: {error}"
            );
            let detail = Value::Object(error.structured_detail());
            assert!(!detail.to_string().contains("field-marker"));
            assert_eq!(server.received_requests().await.unwrap().len(), 1);
        }
    }
}

fn damaged_summary() -> Vec<u8> {
    let mut bytes = response(&row(10, "printer~jam", "")).into_bytes();
    let marker = bytes.iter().position(|&b| b == b'~').unwrap();
    bytes[marker] = 0xff;
    bytes
}

#[tokio::test]
async fn rejects_invalid_utf8_before_searching_by_id() {
    let (server, _tmp, config) = setup_isolated_env().await;
    mount(&server, "Bug.get", 200, damaged_summary()).await;
    mount(&server, SEARCH, 200, response("")).await;
    let (out, result) = lookup(&config, Json, ID).await;
    assert_eq!(result.unwrap_err().exit_code(), 4);
    assert!(out.is_empty());
    assert_eq!(server.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn rejects_invalid_utf8_in_candidates() {
    let (server, _tmp, config) = setup_isolated_env().await;
    mount(&server, SEARCH, 200, damaged_summary()).await;
    let (out, result) = lookup(&config, Json, TEXT).await;
    assert_eq!(result.unwrap_err().exit_code(), 4);
    assert!(out.is_empty());
}

#[tokio::test]
async fn accepts_an_encoded_replacement_character_on_both_reads() {
    let (server, _tmp, config) = setup_isolated_env().await;
    let text = "printer\u{fffd}jam";
    mount(&server, "Bug.get", 200, response(&row(10, text, ""))).await;
    mount(&server, SEARCH, 200, response(&row(11, text, ""))).await;
    let (out, result) = lookup(&config, Json, ID).await;
    result.unwrap();
    assert_eq!(json_envelope_data(&out)[0]["summary"], text);
    let requests = server.received_requests().await.unwrap();
    assert!(std::str::from_utf8(&requests[1].body)
        .unwrap()
        .contains(text));
}

#[tokio::test]
async fn source_failures_stop_before_search() {
    for (reply, code) in [
        (response(""), 2),
        (response(&row(42, "Other", "")), 4),
        (
            response(&(row(10, "First", "") + &row(10, "Second", ""))),
            4,
        ),
        (response(&row(10, "abc", "").replace("summary", "wrong")), 4),
        (response(&row(10, "ab①", "")), 7),
        (fault(102), 4),
        (fault(-32601), 15),
    ] {
        let (server, _tmp, config) = setup_isolated_env().await;
        let server_fault = reply == fault(102);
        mount(&server, "Bug.get", 200, reply).await;
        let (out, result) = lookup(&config, Json, ID).await;
        let error = result.unwrap_err();
        assert_eq!(error.exit_code(), code);
        if server_fault {
            assert_eq!(error.structured_detail()["api_code"], 102);
            assert!(error.to_string().contains("Fault reason"));
        }
        if code == 15 {
            assert_eq!(error.structured_detail()["capability"], "Bug.get");
        }
        assert!(out.is_empty());
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn unavailable_endpoint_and_method_distinct_from_server_errors() {
    for (status, reply, code) in [
        (404, String::new(), 15),
        (405, String::new(), 15),
        (410, String::new(), 15),
        (200, fault(-32601), 15),
        (200, fault(102), 4),
        (403, String::new(), 5),
        (503, String::new(), 5),
    ] {
        let (server, _tmp, config) = setup_isolated_env().await;
        mount(&server, SEARCH, status, reply).await;
        let (out, result) = lookup(&config, Json, TEXT).await;
        assert!(out.is_empty());
        let error = result.unwrap_err();
        assert_eq!(error.exit_code(), code, "{error}");
        let detail = error.structured_detail();
        if status == 200 {
            assert!(error.to_string().contains("Fault reason"));
        }
        if code == 15 {
            assert_eq!(detail["capability"], SEARCH);
            assert_eq!(detail["capability_status"], "absent");
            assert!(error.to_string().contains("XML-RPC"));
        } else if status == 200 {
            assert_eq!(detail["api_code"], 102);
        }
        assert_eq!(detail["transient"], status == 503);
    }
}

#[tokio::test]
async fn login_token_does_not_fall_back_to_anonymous_xmlrpc() {
    let server = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let config = write_config_to(
        &dir,
        &format!(
            "default_server = \"token\"\n[servers.token]\nurl = \"{}\"\ntoken = \"login-token\"\n",
            server.uri()
        ),
    );
    Mock::given(method("GET"))
        .and(path("/rest/version"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"version":"5.2"})))
        .mount(&server)
        .await;
    let (out, result) = lookup(&config, Json, TEXT).await;
    assert_eq!(result.unwrap_err().exit_code(), 9);
    assert!(out.is_empty());
    assert!(server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .all(|r| r.url.path() != "/xmlrpc.cgi"));
}

#[test]
fn inline_lookup_is_a_replay_safe_read() {
    let cli = Cli::try_parse_from([
        "bzr",
        "--server-url",
        "https://example.org",
        "bug",
        "possible-duplicates",
        "--summary",
        "abc",
    ]);
    assert!(cli.is_ok());
    assert!(crate::error::recovery::is_replay_safe(&cli.unwrap()));
}
