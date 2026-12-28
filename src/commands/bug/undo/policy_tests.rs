#![expect(clippy::unwrap_used)]

use crate::commands::bug::undo::tests::{current, file, get, invoke, pair, puts};
use crate::test_helpers::{json_envelope_data, setup_isolated_env};
use serde_json::json;
use wiremock::{
    matchers::{body_json, method},
    Mock, ResponseTemplate,
};

#[tokio::test]
async fn undo_checks_choices_and_logins_once_before_restoring() {
    let (server, _tmp, config) = setup_isolated_env().await;
    current(
        &server,
        1,
        json!({"version":["2"],"target_milestone":"M2","product":"P","assigned_to":"new"}),
    )
    .await;
    get(
        &server,
        "product",
        json!({"products":[{"name":"P","versions":[{"name":"1","is_active":true}],
        "milestones":[{"name":"---","is_active":false}]}]}),
    )
    .await;
    get(
        &server,
        "user",
        json!({"users":[{"id":23,"name":"before","can_login":true}]}),
    )
    .await;
    let data = file(
        &server.uri(),
        &[json!({"version":pair("1","2"),
        "target_milestone":pair("---","M2"),"assigned_to":pair("before","new")})],
    );
    Mock::given(method("PUT"))
        .and(body_json(json!({"version":"1","assigned_to":"before"})))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;
    let (out, _, code) = invoke(&config, &data, &[]).await;
    assert_eq!(code, 0, "{out}");
    assert!(json_envelope_data(&out)["rows"][0]["skipped"]
        .get("target_milestone")
        .is_some());
    let requests = server.received_requests().await.unwrap();
    assert_eq!(
        requests
            .iter()
            .filter(|r| r.url.path() == "/rest/product")
            .count(),
        1
    );
}

#[tokio::test]
async fn undo_inverts_only_proven_single_member_or_clearable_qa() {
    let link = "https://github.com/org/repo/issues/12";
    for (name, delta, value, desired) in [
        (
            "cc",
            pair("", "peer"),
            json!(["peer"]),
            json!({"remove":["peer"]}),
        ),
        (
            "keywords",
            pair("alpha", ""),
            json!([]),
            json!({"add":["alpha"]}),
        ),
        ("see_also", pair(link, ""), json!([]), json!({"add":[link]})),
        ("qa_contact", pair("", "peer"), json!("peer"), json!("")),
    ] {
        let (server, _tmp, config) = setup_isolated_env().await;
        current(&server, 1, json!({(name):value})).await;
        get(
            &server,
            "user",
            json!({"users":[{"name":"peer","id":13,"can_login":true}]}),
        )
        .await;
        get(
            &server,
            "field/bug/keywords",
            json!({"fields":[{"name":"keywords",
            "values":[{"name":"alpha","is_active":true}]}]}),
        )
        .await;
        let data = file(&server.uri(), &[json!({(name):delta})]);
        Mock::given(method("PUT"))
            .and(body_json(json!({(name):desired})))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;
        let (out, _, code) = invoke(&config, &data, &[]).await;
        assert_eq!(code, 0, "{out}");
    }
}

#[tokio::test]
async fn undo_skips_unsafe_ambiguous_and_interacting_changes() {
    let (server, _tmp, config) = setup_isolated_env().await;
    let cases = [
        json!({"cc":pair("","a"),"flags":pair("","review?")}),
        json!({"keywords":pair("","a, b")}),
        json!({"see_also":pair("","https://local/show_bug.cgi?id=1")}),
        json!({"product":pair("A","B"),"version":pair("1","2"),"assigned_to":pair("a","b")}),
        json!({"qa_contact":pair("","a"),"alias":pair("first","second")}),
        json!({"status":pair("OPEN","CLOSED"),"resolution":pair("","FIXED")}),
        json!({"cf_unknown":pair("","a"),"groups":pair("","g"),"blocks":pair("","2")}),
        json!({"remaining_time":pair("0","1"),"work_time":pair("","1")}),
        json!({}),
    ];
    for id in 1..=cases.len() {
        current(&server, id as u64, json!({})).await;
    }
    let (out, _, exit) = invoke(&config, &file(&server.uri(), &cases), &[]).await;
    assert_eq!(exit, 0, "{out}");
    let report = json_envelope_data(&out);
    for (i, fields) in cases.iter().enumerate() {
        assert_eq!(report["rows"][i]["status"], "noop");
        assert_eq!(
            report["rows"][i]["skipped"].as_object().unwrap().len(),
            fields.as_object().unwrap().len()
        );
    }
    assert_eq!(puts(&server).await, 0);
}

#[tokio::test]
async fn undo_does_not_write_on_missing_or_conflicting_current_values() {
    for (name, value) in [
        ("summary", json!("other")),
        ("url", json!(null)),
        ("keywords", json!([])),
    ] {
        let (server, _tmp, config) = setup_isolated_env().await;
        current(&server, 1, json!({(name):value})).await;
        let delta = if name == "keywords" {
            pair("", "added")
        } else {
            pair("old", "added")
        };
        let (out, _, exit) =
            invoke(&config, &file(&server.uri(), &[json!({(name):delta})]), &[]).await;
        assert_eq!(exit, 11, "{out}");
        assert_eq!(puts(&server).await, 0);
    }
}
