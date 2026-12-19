#![expect(clippy::unwrap_used)]

use std::collections::BTreeMap;

use crate::error::BzrError;
use crate::xmlrpc::protocol::Value;

use super::fault_to_error;

#[test]
fn fault_struct_maps_to_api_error() {
    let mut members = BTreeMap::new();
    members.insert("faultCode".into(), Value::Int(102));
    members.insert("faultString".into(), Value::String("Access denied".into()));
    let err = fault_to_error(&Value::Struct(members));
    assert!(
        matches!(&err, BzrError::Api { code, message } if *code == 102 && message == "Access denied"),
        "expected Api error with code 102 and matching message, got {err:?}"
    );
}

#[test]
fn fault_missing_fields_uses_defaults() {
    let err = fault_to_error(&Value::Struct(BTreeMap::new()));
    assert_eq!(err.structured_detail()["api_code"], -1);
    assert_eq!(err.structured_detail()["api_code_status"], "missing");
    assert_eq!(
        err.to_string(),
        "Bugzilla API error: unknown fault (code -1)"
    );
    assert!(!err.is_transport_failure());
}

#[test]
fn non_struct_fault_is_xmlrpc_error() {
    let err = fault_to_error(&Value::String("oops".into()));
    assert!(matches!(err, BzrError::XmlRpc(_)));
    assert_eq!(err.error_type(), "api");
    assert!(!err.structured_detail().contains_key("api_code"));
}

#[test]
fn recovery_fault_code_distinguishes_decoded_missing_malformed_and_real_minus_one() {
    for (code, expected) in [
        (None, Some("missing")),
        (Some(Value::String("bad".into())), Some("malformed")),
        (Some(Value::Int(-1)), None),
    ] {
        let mut members = BTreeMap::new();
        if let Some(code) = code {
            members.insert("faultCode".into(), code);
        }
        let error = fault_to_error(&Value::Struct(members));
        let detail = error.structured_detail();
        assert_eq!(detail["api_code"], -1);
        assert_eq!(
            detail
                .get("api_code_status")
                .and_then(serde_json::Value::as_str),
            expected
        );
        assert_eq!(error.exit_code(), 4);
        assert_eq!(
            error.to_string(),
            "Bugzilla API error: unknown fault (code -1)"
        );
    }
}

#[test]
fn recovery_fault_code_parser_boundary_preserves_numeric_and_protocol_distinctions() {
    for (value, status) in [
        ("<int>-1</int>", None),
        ("<int>102</int>", None),
        ("<string>bad</string>", Some("malformed")),
        ("<boolean>1</boolean>", Some("malformed")),
    ] {
        let xml = format!("<methodResponse><fault><value><struct><member><name>faultCode</name><value>{value}</value></member></struct></value></fault></methodResponse>");
        let error = crate::xmlrpc::protocol::parsing::parse_response(&xml).unwrap_err();
        assert_eq!(
            error
                .structured_detail()
                .get("api_code_status")
                .and_then(serde_json::Value::as_str),
            status
        );
        assert!(!error.is_transport_failure());
    }
    for body in ["<int>bad</int>", "<string>not a struct</string>"] {
        let xml = format!("<methodResponse><fault><value>{body}</value></fault></methodResponse>");
        let error = crate::xmlrpc::protocol::parsing::parse_response(&xml).unwrap_err();
        assert!(error.is_transport_failure());
        assert!(!error.structured_detail().contains_key("api_code"));
        assert!(!error.structured_detail().contains_key("api_code_status"));
    }
}

#[test]
fn recovery_fault_code_context_does_not_expose_echoed_keys() {
    let _guard = crate::bugzilla_auth::active_api_key_test_guard(Some("fixture-secret"));
    let fault = BzrError::XmlRpcFault {
        message: "echo fixture-secret".into(),
        code_status: crate::error::FaultCodeStatus::Malformed,
    };
    let error = BzrError::XmlRpcFallback {
        message: "REST fixture-secret; XML-RPC fixture-secret".into(),
        source: Box::new(fault),
    };
    assert!(!error.to_string().contains("fixture-secret"));
    assert!(!serde_json::to_string(&error.structured_detail())
        .unwrap()
        .contains("fixture-secret"));
}
