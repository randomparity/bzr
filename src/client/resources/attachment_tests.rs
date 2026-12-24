#![expect(clippy::unwrap_used)]

use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::client::test_helpers::{test_client, test_client_hybrid, test_client_xmlrpc};
use crate::error::BzrError;
use crate::types::{FlagStatus, FlagUpdate, UpdateAttachmentParams, UploadAttachmentParams};

fn xmlrpc_fault_response(code: i64, message: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><methodResponse><fault><value><struct>\
            <member><name>faultCode</name><value><int>{code}</int></value></member>\
            <member><name>faultString</name><value><string>{message}</string></value></member>\
        </struct></value></fault></methodResponse>"
    )
}

fn rest_attachments_response_json(ids: &[u64]) -> serde_json::Value {
    let attachments: Vec<serde_json::Value> = ids
        .iter()
        .map(|&id| {
            serde_json::json!({
                "id": id,
                "bug_id": 42,
                "file_name": format!("rest-{id}.txt"),
                "summary": format!("rest {id}"),
                "content_type": "text/plain",
                "creator": "alice@test",
                "creation_time": "2026-01-01T00:00:00Z",
                "last_change_time": "2026-01-01T00:00:00Z",
                "size": 1,
                "data": "YQ==",
                "is_obsolete": false,
                "is_private": false
            })
        })
        .collect();
    serde_json::json!({"bugs": {"42": attachments}})
}

fn xmlrpc_attachments_response(ids: &[u64]) -> String {
    use std::fmt::Write;
    let mut entries = String::new();
    for &id in ids {
        write!(
            entries,
            "<value><struct>\
                <member><name>id</name><value><int>{id}</int></value></member>\
                <member><name>bug_id</name><value><int>42</int></value></member>\
                <member><name>file_name</name><value><string>xmlrpc-{id}.txt</string></value></member>\
                <member><name>summary</name><value><string>xmlrpc {id}</string></value></member>\
                <member><name>content_type</name><value><string>text/plain</string></value></member>\
                <member><name>size</name><value><int>1</int></value></member>\
                <member><name>is_obsolete</name><value><int>0</int></value></member>\
                <member><name>is_private</name><value><int>0</int></value></member>\
                <member><name>data</name><value><base64>aW5saW5lLWRhdGE=</base64></value></member>\
            </struct></value>",
        )
        .unwrap();
    }
    format!(
        "<?xml version=\"1.0\"?><methodResponse><params><param><value><struct>\
            <member><name>bugs</name><value><struct>\
                <member><name>42</name><value><array>\
<data>{entries}</data></array></value></member>\
            </struct></value></member>\
        </struct></value></param></params></methodResponse>"
    )
}

#[tokio::test]
async fn hybrid_uses_xmlrpc_directly_for_attachment_list() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(xmlrpc_attachments_response(&[1, 2, 3])),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let attachments = client.get_attachments(42).await.unwrap();
    assert_eq!(attachments.len(), 3);
    assert_eq!(attachments[0].file_name.as_deref(), Some("xmlrpc-1.txt"));
    assert!(attachments
        .iter()
        .all(|attachment| attachment.data.is_none()));
}

#[tokio::test]
async fn xmlrpc_mode_attachment_list_omits_unsolicited_data() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200).set_body_string(xmlrpc_attachments_response(&[7])))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_xmlrpc(&mock.uri());
    let attachments = client.get_attachments(42).await.unwrap();

    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].id, 7);
    assert!(attachments
        .iter()
        .all(|attachment| attachment.data.is_none()));
}

#[tokio::test]
async fn hybrid_xmlrpc_transport_error_falls_back_to_rest_for_attachment_list() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(502))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rest_attachments_response_json(&[10, 11])),
        )
        .expect(2)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let attachments = client.get_attachments(42).await.unwrap();
    assert_eq!(attachments.len(), 2);
    assert_eq!(client.list_attachments(42).await.unwrap().len(), 2);
    assert_eq!(attachments[0].file_name.as_deref(), Some("rest-10.txt"));
    assert!(attachments
        .iter()
        .all(|attachment| attachment.data.is_none()));
}

#[tokio::test]
async fn hybrid_xmlrpc_fault_does_not_fall_back_to_rest_for_attachment_list() {
    // An XML-RPC `<fault>` (e.g. permission denied) is a domain error, not a
    // transport failure: `is_transport_failure()` is false for `BzrError::Api`,
    // so Hybrid mode must propagate it instead of silently retrying via REST,
    // where the same call would return a permission-filtered (and therefore
    // wrong) result. Regression guard for issue #136.
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(xmlrpc_fault_response(410, "You are not authorized")),
        )
        .expect(2)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rest_attachments_response_json(&[99])),
        )
        .expect(0)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    assert_eq!(
        client.list_attachments(42).await.unwrap_err().exit_code(),
        4
    );
    let err = client.get_attachments(42).await.unwrap_err();
    assert!(
        matches!(&err, BzrError::Api { code, .. } if *code == 410),
        "expected Api error with code 410, got {err:?}"
    );
}

#[tokio::test]
async fn rest_mode_uses_rest_only_for_attachment_list() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .and(query_param("exclude_fields", "data"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rest_attachments_response_json(&[5])),
        )
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let attachments = client.get_attachments(42).await.unwrap();
    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].id, 5);
    assert!(attachments
        .iter()
        .all(|attachment| attachment.data.is_none()));
}

fn xmlrpc_attachment_by_id_response(id: u64, is_private: bool) -> String {
    format!(
        "<?xml version=\"1.0\"?><methodResponse><params><param><value><struct>\
            <member><name>attachments</name><value><struct>\
                <member><name>{id}</name><value><struct>\
                    <member><name>id</name><value><int>{id}</int></value></member>\
                    <member><name>bug_id</name><value><int>42</int></value></member>\
                    <member><name>file_name</name><value><string>x-{id}.txt</string></value></member>\
                    <member><name>summary</name><value><string>x</string></value></member>\
                    <member><name>content_type</name><value><string>text/plain</string></value></member>\
                    <member><name>size</name><value><int>1</int></value></member>\
                    <member><name>is_obsolete</name><value><int>0</int></value></member>\
                    <member><name>is_private</name><value><int>{p}</int></value></member>\
                </struct></value></member>\
            </struct></value></member>\
        </struct></value></param></params></methodResponse>",
        p = u8::from(is_private),
    )
}

fn rest_attachment_by_id_response_json(id: u64) -> serde_json::Value {
    serde_json::json!({
        "attachments": {
            id.to_string(): {
                "id": id,
                "bug_id": 42,
                "file_name": format!("rest-{id}.txt"),
                "summary": "rest",
                "content_type": "text/plain",
                "creator": "alice@test",
                "creation_time": "2026-01-01T00:00:00Z",
                "last_change_time": "2026-01-01T00:00:00Z",
                "size": 1,
                "is_obsolete": false,
                "is_private": false,
                "data": "aGVsbG8="
            }
        }
    })
}

fn rest_attachment_by_id_value(id: u64, name: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id,
        "bug_id": 42,
        "file_name": name,
        "summary": "rest",
        "content_type": "text/plain",
        "creator": "alice@test",
        "creation_time": "2026-01-01T00:00:00Z",
        "last_change_time": "2026-01-01T00:00:00Z",
        "size": 1,
        "data": "QQ==",
        "is_obsolete": false,
        "is_private": false
    })
}

#[tokio::test]
async fn rest_attachment_by_id_selects_requested_id_from_keyed_and_flat_envelopes() {
    for envelope in [
        serde_json::json!({"attachments": {
            "100": rest_attachment_by_id_value(100, "leading.txt"),
            "200": rest_attachment_by_id_value(200, "requested.txt")
        }}),
        serde_json::json!({"attachments": [
            rest_attachment_by_id_value(100, "leading.txt"),
            rest_attachment_by_id_value(200, "requested.txt")
        ]}),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/rest/bug/attachment/200"))
            .respond_with(ResponseTemplate::new(200).set_body_json(envelope))
            .expect(2)
            .mount(&mock)
            .await;

        let client = test_client(&mock.uri());
        let attachment = client.get_attachment_metadata(200).await.unwrap();
        assert_eq!(attachment.id, 200);
        assert_eq!(attachment.file_name.as_deref(), Some("requested.txt"));

        let (filename, mut stream) = client.download_attachment(200).await.unwrap();
        assert_eq!(filename, "requested.txt");
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut stream, &mut bytes).unwrap();
        assert_eq!(bytes, b"A");
    }
}

#[tokio::test]
async fn rest_attachment_by_id_returns_not_found_for_known_missing_envelopes() {
    for envelope in [
        serde_json::json!({"attachments": {}}),
        serde_json::json!({"attachments": []}),
        serde_json::json!({"attachments": {
            "100": rest_attachment_by_id_value(100, "other.txt")
        }}),
        serde_json::json!({"attachments": [
            rest_attachment_by_id_value(100, "other.txt")
        ]}),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/rest/bug/attachment/200"))
            .respond_with(ResponseTemplate::new(200).set_body_json(envelope))
            .expect(2)
            .mount(&mock)
            .await;

        let client = test_client(&mock.uri());
        for result in [
            client.get_attachment_metadata(200).await.map(|_| ()),
            client.download_attachment(200).await.map(|_| ()),
        ] {
            assert!(
                matches!(result, Err(BzrError::NotFound { .. })),
                "recognized envelope missing attachment must be NotFound: {result:?}"
            );
        }
    }
}

#[tokio::test]
async fn rest_attachment_by_id_rejects_malformed_keyed_sibling_before_selection() {
    for envelope in [
        serde_json::json!({"attachments": {
            "bad": 1,
            "200": rest_attachment_by_id_value(200, "requested.txt")
        }}),
        serde_json::json!({"attachments": {
            "bad": 1
        }}),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/rest/bug/attachment/200"))
            .respond_with(ResponseTemplate::new(200).set_body_json(envelope))
            .expect(2)
            .mount(&mock)
            .await;

        let client = test_client(&mock.uri());
        for result in [
            client.get_attachment_metadata(200).await.map(|_| ()),
            client.download_attachment(200).await.map(|_| ()),
        ] {
            assert!(
                matches!(result, Err(BzrError::Deserialize(_))),
                "malformed keyed sibling must be decoded before selection: {result:?}"
            );
        }
    }
}

#[tokio::test]
async fn rest_attachment_by_id_rejects_missing_or_scalar_envelope() {
    for envelope in [
        serde_json::json!({}),
        serde_json::json!({"attachments": 42}),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/rest/bug/attachment/200"))
            .respond_with(ResponseTemplate::new(200).set_body_json(envelope))
            .expect(2)
            .mount(&mock)
            .await;

        let client = test_client(&mock.uri());
        for result in [
            client.get_attachment_metadata(200).await.map(|_| ()),
            client.download_attachment(200).await.map(|_| ()),
        ] {
            assert!(
                matches!(result, Err(BzrError::Deserialize(_))),
                "missing or scalar envelope must be a deserialize error: {result:?}"
            );
        }
    }
}

#[tokio::test]
async fn rest_attachment_by_id_rejects_key_with_mismatched_embedded_id() {
    let envelope = serde_json::json!({"attachments": {
        "200": rest_attachment_by_id_value(100, "wrong.txt")
    }});
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/200"))
        .respond_with(ResponseTemplate::new(200).set_body_json(envelope))
        .expect(2)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    for result in [
        client.get_attachment_metadata(200).await.map(|_| ()),
        client.download_attachment(200).await.map(|_| ()),
    ] {
        assert!(
            matches!(result, Err(BzrError::Deserialize(_))),
            "keyed envelope with mismatched embedded ID must be rejected: {result:?}"
        );
    }
}

#[tokio::test]
async fn hybrid_uses_xmlrpc_directly_for_get_attachment() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/2001"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(xmlrpc_attachment_by_id_response(2001, true)),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let attachment = client.get_attachment_metadata(2001).await.unwrap();
    assert_eq!(attachment.id, 2001);
    assert_eq!(attachment.is_private, Some(true));
    assert_eq!(attachment.file_name.as_deref(), Some("x-2001.txt"));
}

#[tokio::test]
async fn hybrid_xmlrpc_transport_error_falls_back_to_rest_for_get_attachment() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(502))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/2002"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rest_attachment_by_id_response_json(2002)),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let attachment = client.get_attachment_metadata(2002).await.unwrap();
    assert_eq!(attachment.id, 2002);
    assert_eq!(attachment.file_name.as_deref(), Some("rest-2002.txt"));
}

#[tokio::test]
async fn hybrid_xmlrpc_fault_does_not_fall_back_to_rest_for_get_attachment() {
    // Mirror of the list-path regression: a server-side fault for `Bug.attachments`
    // by attachment id must propagate as `BzrError::Api`, not silently fall through
    // to REST where private content is filtered (issue #133/#136).
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(xmlrpc_fault_response(410, "You are not authorized")),
        )
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/2002"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rest_attachment_by_id_response_json(2002)),
        )
        .expect(0)
        .mount(&mock)
        .await;

    let client = test_client_hybrid(&mock.uri());
    let err = client.get_attachment_metadata(2002).await.unwrap_err();
    assert!(
        matches!(&err, BzrError::Api { code, .. } if *code == 410),
        "expected Api error with code 410, got {err:?}"
    );
}

#[tokio::test]
async fn rest_mode_uses_rest_only_for_get_attachment() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/2003"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(rest_attachment_by_id_response_json(2003)),
        )
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let attachment = client.get_attachment_metadata(2003).await.unwrap();
    assert_eq!(attachment.id, 2003);
}

#[tokio::test]
async fn xmlrpc_mode_skips_rest_for_get_attachment() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/2004"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(xmlrpc_attachment_by_id_response(2004, false)),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_xmlrpc(&mock.uri());
    let attachment = client.get_attachment_metadata(2004).await.unwrap();
    assert_eq!(attachment.id, 2004);
}

#[tokio::test]
async fn xmlrpc_mode_skips_rest_for_attachment_list() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(xmlrpc_attachments_response(&[7, 8, 9])),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_xmlrpc(&mock.uri());
    let attachments = client.get_attachments(42).await.unwrap();
    assert_eq!(attachments.len(), 3);
}

#[tokio::test]
async fn update_attachment_sends_put() {
    let mock = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/rest/bug/attachment/100"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": [{"id": 100, "changes": {}}]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let params = UpdateAttachmentParams {
        is_obsolete: Some(true),
        summary: Some("Updated patch".into()),
        ..Default::default()
    };
    client.update_attachment(100, &params).await.unwrap();
}

#[tokio::test]
async fn upload_attachment_private_sets_is_private_in_body() {
    use wiremock::matchers::body_string_contains;
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/bug/1/attachment"))
        .and(body_string_contains("\"is_private\":true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ids": [301]})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let id = client
        .upload_attachment(&UploadAttachmentParams {
            bug_id: 1,
            file_name: "secret.bin".into(),
            summary: "secret".into(),
            content_type: "application/octet-stream".into(),
            data: b"shh".to_vec(),
            flags: Vec::new(),
            is_private: true,
            comment: None,
            is_patch: false,
        })
        .await
        .unwrap();
    assert_eq!(id, 301);
}

#[tokio::test]
async fn upload_attachment_accepts_string_id() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/bug/1/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ids": ["301"]})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let id = client
        .upload_attachment(&UploadAttachmentParams {
            bug_id: 1,
            file_name: "string-id.txt".into(),
            summary: "string ID".into(),
            content_type: "text/plain".into(),
            data: b"content".to_vec(),
            flags: Vec::new(),
            is_private: false,
            comment: None,
            is_patch: false,
        })
        .await
        .unwrap();

    assert_eq!(id, 301);
}

#[tokio::test]
async fn upload_attachment_rejects_malformed_id() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/bug/1/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ids": [true]})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client
        .upload_attachment(&UploadAttachmentParams {
            bug_id: 1,
            file_name: "malformed-id.txt".into(),
            summary: "malformed ID".into(),
            content_type: "text/plain".into(),
            data: b"content".to_vec(),
            flags: Vec::new(),
            is_private: false,
            comment: None,
            is_patch: false,
        })
        .await
        .unwrap_err();

    assert!(
        matches!(err, BzrError::Deserialize(_)),
        "expected deserialize error, got {err:?}"
    );
}

#[tokio::test]
async fn upload_attachment_rejects_empty_id_list() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/bug/1/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ids": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let err = client
        .upload_attachment(&UploadAttachmentParams {
            bug_id: 1,
            file_name: "empty-id-list.txt".into(),
            summary: "empty IDs".into(),
            content_type: "text/plain".into(),
            data: b"content".to_vec(),
            flags: Vec::new(),
            is_private: false,
            comment: None,
            is_patch: false,
        })
        .await
        .unwrap_err();

    assert!(
        matches!(err, BzrError::DataIntegrity(ref message) if message == "no attachment ID returned"),
        "expected data-integrity error, got {err:?}"
    );
}

#[tokio::test]
async fn upload_attachment_public_omits_is_private_or_sets_false() {
    use wiremock::matchers::body_string_contains;
    let mock = MockServer::start().await;
    // Public uploads must not send is_private:true. They may either omit
    // the field or send is_private:false.
    Mock::given(method("POST"))
        .and(path("/rest/bug/1/attachment"))
        .and(body_string_contains("\"is_private\":false"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ids": [302]})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let id = client
        .upload_attachment(&UploadAttachmentParams {
            bug_id: 1,
            file_name: "public.txt".into(),
            summary: "public".into(),
            content_type: "text/plain".into(),
            data: b"hello".to_vec(),
            flags: Vec::new(),
            is_private: false,
            comment: None,
            is_patch: false,
        })
        .await
        .unwrap();
    assert_eq!(id, 302);
}

#[tokio::test]
async fn upload_attachment_with_flags_sends_flags() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/bug/1/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ids": [200]})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let flags = vec![FlagUpdate {
        name: "review".into(),
        status: FlagStatus::Request,
        requestee: Some("alice@example.com".into()),
    }];
    let id = client
        .upload_attachment(&UploadAttachmentParams {
            bug_id: 1,
            file_name: "test.txt".into(),
            summary: "test".into(),
            content_type: "text/plain".into(),
            data: b"hello".to_vec(),
            flags,
            is_private: false,
            comment: None,
            is_patch: false,
        })
        .await
        .unwrap();
    assert_eq!(id, 200);
}

#[tokio::test]
async fn upload_attachment_with_comment_sends_comment() {
    use wiremock::matchers::body_string_contains;
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/bug/1/attachment"))
        .and(body_string_contains("\"comment\":\"see this\""))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ids": [400]})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let id = client
        .upload_attachment(&UploadAttachmentParams {
            bug_id: 1,
            file_name: "patch.diff".into(),
            summary: "fix".into(),
            content_type: "text/x-diff".into(),
            data: b"diff --git".to_vec(),
            flags: Vec::new(),
            is_private: false,
            comment: Some("see this".into()),
            is_patch: false,
        })
        .await
        .unwrap();
    assert_eq!(id, 400);
}

#[tokio::test]
async fn upload_attachment_with_is_patch_sends_is_patch_true() {
    use wiremock::matchers::body_string_contains;
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/bug/1/attachment"))
        .and(body_string_contains("\"is_patch\":true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ids": [500]})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let id = client
        .upload_attachment(&UploadAttachmentParams {
            bug_id: 1,
            file_name: "fix.patch".into(),
            summary: "fix".into(),
            content_type: "text/plain".into(),
            data: b"diff --git".to_vec(),
            flags: Vec::new(),
            is_private: false,
            comment: None,
            is_patch: true,
        })
        .await
        .unwrap();
    assert_eq!(id, 500);
}

#[tokio::test]
async fn upload_attachment_without_comment_omits_comment() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/bug/1/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ids": [401]})))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let _ = client
        .upload_attachment(&UploadAttachmentParams {
            bug_id: 1,
            file_name: "f.txt".into(),
            summary: "f".into(),
            content_type: "text/plain".into(),
            data: b"x".to_vec(),
            flags: Vec::new(),
            is_private: false,
            comment: None,
            is_patch: false,
        })
        .await
        .unwrap();

    let received = mock.received_requests().await.unwrap();
    assert_eq!(received.len(), 1, "expected exactly one POST request");
    let body = std::str::from_utf8(&received[0].body).unwrap();
    assert!(
        !body.contains("\"comment\""),
        "comment field should be omitted when None, but body contained it: {body}"
    );
}

#[tokio::test]
async fn get_attachments_accepts_bugs_envelope() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": {
                "42": [
                    {
                        "id": 100,
                        "bug_id": 42,
                        "file_name": "patch.diff",
                        "summary": "test patch",
                        "content_type": "text/plain",
                        "creator": "alice@example.com",
                        "creation_time": "2026-01-01T00:00:00Z",
                        "last_change_time": "2026-01-01T00:00:00Z",
                        "size": 100,
                        "is_obsolete": false,
                        "is_patch": true,
                        "is_private": false
                    }
                ]
            },
            "attachments": {}
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let attachments = client.get_attachments(42).await.unwrap();
    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].id, 100);
    assert_eq!(attachments[0].file_name.as_deref(), Some("patch.diff"));
}

#[tokio::test]
async fn get_attachments_accepts_flat_attachments_envelope() {
    // Some Bugzilla 5.0.x deployments (e.g. IBM LTC) return only an
    // `attachments` array, no `bugs` key. Issue #135.
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": [
                {
                    "id": 200,
                    "bug_id": 42,
                    "file_name": "alt.diff",
                    "summary": "alt-envelope patch",
                    "content_type": "text/plain",
                    "creator": "bob@example.com",
                    "creation_time": "2026-01-01T00:00:00Z",
                    "last_change_time": "2026-01-01T00:00:00Z",
                    "size": 50,
                    "is_obsolete": false,
                    "is_patch": true,
                    "is_private": false
                }
            ]
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let attachments = client.get_attachments(42).await.unwrap();
    assert_eq!(attachments.len(), 1);
    assert_eq!(attachments[0].id, 200);
    assert_eq!(attachments[0].file_name.as_deref(), Some("alt.diff"));
}

#[tokio::test]
async fn get_attachments_prefers_bugs_when_both_envelopes_populated() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": {
                "42": [
                    {
                        "id": 100,
                        "bug_id": 42,
                        "file_name": "from_bugs.diff",
                        "summary": "from bugs",
                        "content_type": "text/plain",
                        "creator": "alice@example.com",
                        "creation_time": "2026-01-01T00:00:00Z",
                        "last_change_time": "2026-01-01T00:00:00Z",
                        "size": 1,
                        "is_obsolete": false,
                        "is_patch": true,
                        "is_private": false
                    }
                ]
            },
            "attachments": [
                {
                    "id": 200,
                    "bug_id": 42,
                    "file_name": "from_attachments.diff",
                    "summary": "from attachments",
                    "content_type": "text/plain",
                    "creator": "bob@example.com",
                    "creation_time": "2026-01-01T00:00:00Z",
                    "last_change_time": "2026-01-01T00:00:00Z",
                    "size": 1,
                    "is_obsolete": false,
                    "is_patch": true,
                    "is_private": false
                }
            ]
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let attachments = client.get_attachments(42).await.unwrap();
    assert_eq!(attachments.len(), 1);
    assert_eq!(
        attachments[0].file_name.as_deref(),
        Some("from_bugs.diff"),
        "should prefer bugs-keyed envelope when both present"
    );
}

#[tokio::test]
async fn get_attachments_falls_through_when_bugs_map_empty_and_flat_populated() {
    // Regression: an empty top-level `bugs` map (no bug ID acknowledged)
    // alongside a populated flat `attachments` array used to silently
    // return [] because the bugs extractor swallowed the empty case.
    // The bugs extractor now returns Err on an empty top-level map so
    // try_envelopes falls through to the flat extractor.
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": {},
            "attachments": [
                {
                    "id": 300,
                    "bug_id": 42,
                    "file_name": "from_flat.diff",
                    "summary": "from flat envelope",
                    "content_type": "text/plain",
                    "creator": "alice@example.com",
                    "creation_time": "2026-01-01T00:00:00Z",
                    "last_change_time": "2026-01-01T00:00:00Z",
                    "size": 1,
                    "is_obsolete": false,
                    "is_patch": true,
                    "is_private": false
                }
            ]
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let attachments = client.get_attachments(42).await.unwrap();
    assert_eq!(
        attachments.len(),
        1,
        "should fall through to flat envelope, not return empty"
    );
    assert_eq!(attachments[0].file_name.as_deref(), Some("from_flat.diff"));
}

#[tokio::test]
async fn get_attachments_returns_empty_when_bug_acknowledged_with_no_attachments() {
    // Legitimate empty case: server acknowledges bug 42 but reports no
    // attachments. Must return Ok([]) — NOT fall through to flat (where
    // the empty {} would fail to deserialize as Vec) and NOT error.
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "bugs": {"42": []},
            "attachments": {}
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let attachments = client.get_attachments(42).await.unwrap();
    assert!(
        attachments.is_empty(),
        "no attachments expected: {attachments:?}"
    );
}

#[tokio::test]
async fn get_attachment_metadata_excludes_data_field() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9876"))
        .and(wiremock::matchers::query_param("exclude_fields", "data"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": {
                "9876": {
                    "id": 9876,
                    "bug_id": 42,
                    "file_name": "patch.diff",
                    "summary": "a patch",
                    "content_type": "text/plain",
                    "size": 1234,
                    "is_patch": 1
                }
            }
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let att = client.get_attachment_metadata(9876).await.unwrap();
    assert_eq!(att.id, 9876);
    assert_eq!(att.file_name.as_deref(), Some("patch.diff"));
    assert_eq!(att.is_patch, Some(true));
    assert!(att.data.is_none(), "metadata fetch must not carry bytes");
}

#[tokio::test]
async fn get_attachment_metadata_strips_data_even_if_server_returns_it() {
    // Defense in depth: a server that ignores `exclude_fields` and returns the
    // bytes anyway must still not leak them through the metadata path.
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/9876"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": {
                "9876": {
                    "id": 9876,
                    "bug_id": 42,
                    "file_name": "patch.diff",
                    "summary": "a patch",
                    "content_type": "text/plain",
                    "size": 5,
                    "data": "aGVsbG8="
                }
            }
        })))
        .mount(&mock)
        .await;

    let client = test_client(&mock.uri());
    let att = client.get_attachment_metadata(9876).await.unwrap();
    assert!(
        att.data.is_none(),
        "data must be stripped even when the server returns it"
    );
}

#[tokio::test]
async fn get_attachment_metadata_xmlrpc_uses_xmlrpc_and_strips_data() {
    let mock = MockServer::start().await;
    // REST must not be touched in xmlrpc mode.
    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/2004"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_string(xmlrpc_attachment_by_id_response(2004, true)),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let client = test_client_xmlrpc(&mock.uri());
    let att = client.get_attachment_metadata(2004).await.unwrap();
    assert_eq!(att.id, 2004);
    assert_eq!(att.is_private, Some(true));
    assert!(
        att.data.is_none(),
        "metadata path must strip bytes in xmlrpc mode"
    );
}

#[tokio::test]
async fn attachment_stream_download_exceeds_structured_body_limit() {
    let mock = MockServer::start().await;
    let payload = "QUFB".repeat(16 * 1024 * 1024 + 1);
    Mock::given(method("GET"))
        .and(path("/rest/bug/attachment/756"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "attachments": {"756": {"id": 756, "file_name": "large.bin", "data": payload}}
        })))
        .mount(&mock)
        .await;
    let mut client = test_client(&mock.uri());
    // This >64 MiB fixture must cross the real structured-response limit.
    // The normal 30s whole-request deadline also includes streaming decode and
    // staging to disk, which can exceed it under CI load/coverage instrumentation.
    // Allow 120s here without changing production timeout policy or shrinking
    // the fixture so far that the buffered-response regression would go undetected.
    client.http = crate::tls::build_tls_client(
        &crate::tls::TlsConfig::default(),
        std::time::Duration::from_secs(120),
    )
    .unwrap();
    let result = client.download_attachment(756).await;
    assert!(result.is_ok(), "large attachment must download: {result:?}");
    let (name, mut data) = result.unwrap();
    assert_eq!(name, "large.bin");
    assert_eq!(data.limit(), 48 * 1024 * 1024 + 3);
    let mut first = [0; 3];
    std::io::Read::read_exact(&mut data, &mut first).unwrap();
    assert_eq!(&first, b"AAA");
    assert_eq!(
        std::io::copy(&mut data, &mut std::io::sink()).unwrap(),
        48 * 1024 * 1024
    );
}

#[tokio::test]
async fn attachment_stream_download_selects_requested_record_after_data() {
    use std::io::Read;
    let mock = MockServer::start().await;
    Mock::given(method("GET")).and(path("/rest/bug/attachment/756"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"{"attachments":[{"data":"QQ==","id":755,"file_name":"wrong"},{"data":"Qg==","id":756,"file_name":"wanted"}]}"#))
        .mount(&mock).await;
    let (name, mut stream) = test_client(&mock.uri())
        .download_attachment(756)
        .await
        .unwrap();
    let mut data = Vec::new();
    stream.read_to_end(&mut data).unwrap();
    assert_eq!(name, "wanted");
    assert_eq!(data, b"B");
}

#[tokio::test]
async fn attachment_stream_download_rejects_xmlrpc_mismatched_id_and_truncation() {
    let valid = xmlrpc_attachment_by_id_response(756, true).replace(
        "<member><name>size</name>",
        "<member><name>data</name><value><base64>QQ==</base64></value></member><member><name>size</name>",
    );
    for body in [
        valid.replace("<int>756</int>", "<int>757</int>"),
        valid.trim_end_matches("</methodResponse>").to_owned(),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/xmlrpc.cgi"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .mount(&mock)
            .await;
        assert!(test_client_xmlrpc(&mock.uri())
            .download_attachment(756)
            .await
            .is_err());
    }
}

#[tokio::test]
async fn attachment_stream_metadata_omits_data_in_xmlrpc_requests() {
    use wiremock::matchers::body_string_contains;
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .and(body_string_contains("<name>exclude_fields</name>"))
        .and(body_string_contains("<string>data</string>"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(xmlrpc_attachment_by_id_response(756, true)),
        )
        .expect(1)
        .mount(&mock)
        .await;
    let attachment = test_client_xmlrpc(&mock.uri())
        .get_attachment_metadata(756)
        .await
        .unwrap();
    assert_eq!(attachment.id, 756);
    assert!(attachment.data.is_none());
}

// ── Issue #1446: `list_attachments` checks which bug the records belong to ──

fn record(id: u64, bug_id: Option<u64>) -> serde_json::Value {
    let mut value = serde_json::json!({"id": id, "file_name": "a.txt", "data": "YQ=="});
    if let Some(bug_id) = bug_id {
        value["bug_id"] = bug_id.into();
    }
    value
}

async fn list_rest(body: serde_json::Value) -> crate::error::Result<Vec<(u64, Option<u64>)>> {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .and(query_param("exclude_fields", "data"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(&mock)
        .await;
    let listed = test_client(&mock.uri()).list_attachments(42).await?;
    assert!(listed.iter().all(|a| a.data.is_none()));
    Ok(listed.iter().map(|a| (a.id, a.bug_id)).collect())
}

#[tokio::test]
async fn list_attachments_rest_reads_only_the_requested_bug() {
    let own = record(1, Some(42));
    let other = record(7, Some(7));
    for (body, expected) in [
        (serde_json::json!({"bugs": {"42": []}}), vec![]),
        (
            serde_json::json!({"bugs": {"7": [other], "42": [own], "99": []}}),
            vec![(1, Some(42))],
        ),
        (
            serde_json::json!({"bugs": {"42": [record(1, None)]}}),
            vec![(1, None)],
        ),
        (
            serde_json::json!({"bugs": {}, "attachments": [own]}),
            vec![(1, Some(42))],
        ),
        (serde_json::json!({"bugs": {}, "attachments": []}), vec![]),
        (
            serde_json::json!({"attachments": [record(1, None)]}),
            vec![(1, None)],
        ),
    ] {
        assert_eq!(list_rest(body.clone()).await.unwrap(), expected, "{body}");
    }
}

#[tokio::test]
async fn list_attachments_rest_reports_a_missing_or_wrong_bug() {
    let own = record(1, Some(42));
    let other = record(7, Some(7));
    for (body, exit) in [
        (serde_json::json!({"bugs": {"7": [other]}}), 2),
        (
            serde_json::json!({"bugs": {"7": []}, "attachments": [own]}),
            2,
        ),
        (serde_json::json!({"bugs": {}, "attachments": {}}), 2),
        (serde_json::json!({"bugs": {}}), 2),
        (serde_json::json!({"bugs": {"42": [own, other]}}), 10),
        (serde_json::json!({"attachments": [other]}), 10),
        (serde_json::json!({"bugs": {"42": [{"id": "x"}]}}), 8),
        (serde_json::json!({"unrelated": true}), 8),
    ] {
        let error = list_rest(body.clone()).await.unwrap_err();
        assert_eq!(error.exit_code(), exit, "{body}: {error}");
        assert_eq!(error.is_permissive_bug_view_error(), exit == 2, "{body}");
    }
}

fn xmlrpc_bugs_response(bugs: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><methodResponse><params><param><value><struct>{bugs}\
        </struct></value></param></params></methodResponse>"
    )
}

#[tokio::test]
async fn list_attachments_xmlrpc_reports_a_missing_or_wrong_bug() {
    let empty_map =
        xmlrpc_bugs_response("<member><name>bugs</name><value><struct></struct></value></member>");
    let own = xmlrpc_attachments_response(&[7]);
    let bug_42 = "<member><name>bug_id</name><value><int>42</int></value></member>";
    for (body, expected) in [
        (own.clone(), Ok(vec![Some(42)])),
        (own.replace(bug_42, ""), Ok(vec![None])),
        (xmlrpc_attachments_response(&[]), Ok(vec![])),
        (empty_map, Err(2)),
        (xmlrpc_bugs_response(""), Err(2)),
        (own.replace("<name>42</name>", "<name>43</name>"), Err(2)),
        (own.replace(bug_42, &bug_42.replace("42", "43")), Err(10)),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/xmlrpc.cgi"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body.clone()))
            .mount(&mock)
            .await;
        // No REST answer is mounted, so a Hybrid read that used REST would exit 5.
        for client in [test_client_xmlrpc, test_client_hybrid] {
            let listed = client(&mock.uri())
                .list_attachments(42)
                .await
                .map(|all| all.iter().map(|a| a.bug_id).collect::<Vec<_>>())
                .map_err(|error| error.exit_code());
            assert_eq!(listed, expected, "{body}");
        }
    }
}

/// `attachment download --bug` still reads through the unchecked call.
#[tokio::test]
async fn get_attachments_keeps_accepting_another_bugs_answer() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/bug/42/attachment"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"bugs": {"7": [record(7, Some(7))]}})),
        )
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/xmlrpc.cgi"))
        .respond_with(ResponseTemplate::new(200).set_body_string(xmlrpc_bugs_response("")))
        .mount(&mock)
        .await;

    let rest = test_client(&mock.uri()).get_attachments(42).await.unwrap();
    assert_eq!(rest[0].bug_id, Some(7));
    let xmlrpc = test_client_xmlrpc(&mock.uri());
    assert!(xmlrpc.get_attachments(42).await.unwrap().is_empty());
}
