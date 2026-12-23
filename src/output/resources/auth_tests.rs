#![expect(clippy::unwrap_used)]

use super::AuthResult;

#[test]
fn auth_results_only_serialize_alias_and_discriminators() {
    for (result, action) in [
        (AuthResult::logged_in("named"), "logged-in"),
        (AuthResult::logged_out("named"), "logged-out"),
    ] {
        assert_eq!(
            serde_json::to_value(result).unwrap(),
            serde_json::json!({"server": "named", "resource": "auth", "action": action})
        );
    }
}
