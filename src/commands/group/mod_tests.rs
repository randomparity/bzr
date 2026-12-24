#![expect(clippy::unwrap_used)]

use crate::cli::GroupAction;

fn create_action() -> GroupAction {
    GroupAction::Create {
        from_json: None,
        name: Some("new-group".into()),
        description: Some("A test group".into()),
        is_active: Some(true),
    }
}

fn update_action() -> GroupAction {
    GroupAction::Update {
        from_json: None,
        group: Some("admin".into()),
        description: Some("Updated".into()),
        is_active: None,
    }
}

#[test]
fn capabilities_are_anonymous_for_reads() {
    let list = super::capabilities(&GroupAction::ListUsers {
        group: "admin".into(),
        details: false,
        projection: crate::cli::ProjectionArgs::default(),
    });
    assert!(!list.supports_dry_run());
    assert_eq!(list.credential_requirement(), None);

    let view = super::capabilities(&GroupAction::View {
        group: "admin".into(),
        projection: crate::cli::ProjectionArgs::default(),
    });
    assert!(!view.supports_dry_run());
    assert_eq!(view.credential_requirement(), None);
}

#[test]
fn capabilities_allow_dry_run_and_credentials_for_membership_writes() {
    let add = super::capabilities(&GroupAction::AddUser {
        group: "admin".into(),
        user: "alice@test.com".into(),
    });
    assert!(add.supports_dry_run());
    assert_eq!(add.credential_requirement(), Some("group add-user"));

    let remove = super::capabilities(&GroupAction::RemoveUser {
        group: "admin".into(),
        user: "bob@test.com".into(),
    });
    assert!(remove.supports_dry_run());
    assert_eq!(remove.credential_requirement(), Some("group remove-user"));
}

#[test]
fn capabilities_allow_dry_run_and_credentials_for_create_update() {
    let create = super::capabilities(&create_action());
    assert!(create.supports_dry_run());
    assert_eq!(create.credential_requirement(), Some("group create"));

    let update = super::capabilities(&update_action());
    assert!(update.supports_dry_run());
    assert_eq!(update.credential_requirement(), Some("group update"));
}

async fn run_membership(
    action: &GroupAction,
    format: crate::types::OutputFormat,
    dry_run: bool,
) -> (crate::error::Result<()>, String) {
    let (_tmp, config_path) = crate::test_helpers::setup_empty_isolated_env();
    let mut io = crate::test_helpers::CapturedIo::new();
    let result = super::execute(
        action,
        &crate::commands::runtime::invocation::CommandContext::new(None, format, None)
            .with_config_path_override(Some(config_path))
            .with_dry_run(dry_run),
        &mut io.writers(),
    )
    .await;
    (result, io.out_str().to_string())
}

fn membership_actions(user: &str) -> [(&'static str, GroupAction); 2] {
    let (group, user) = ("testers".to_string(), user.to_string());
    [
        (
            "add",
            GroupAction::AddUser {
                group: group.clone(),
                user: user.clone(),
            },
        ),
        ("remove", GroupAction::RemoveUser { group, user }),
    ]
}

#[tokio::test]
async fn membership_dry_run_previews_without_a_server() {
    let lines = [
        "Would add user 'alice@example.com' to group 'testers'\n",
        "Would remove user 'alice@example.com' from group 'testers'\n",
    ];
    for ((operation, action), line) in membership_actions("alice@example.com").iter().zip(lines) {
        let (result, out) = run_membership(action, crate::types::OutputFormat::Json, true).await;
        result.unwrap();
        assert_eq!(
            crate::test_helpers::json_envelope_data(&out),
            serde_json::json!({
                "resource": "group",
                "action": "dry-run",
                "ids": [],
                "changes": {
                    "operation": operation,
                    "user": "alice@example.com",
                    "group": "testers",
                },
            })
        );
        let (result, out) = run_membership(action, crate::types::OutputFormat::Table, true).await;
        result.unwrap();
        assert_eq!(out, line);
    }
}

#[tokio::test]
async fn membership_rejects_an_unusable_user_offline_in_both_modes() {
    for dry_run in [false, true] {
        for user in ["", ".", ".."] {
            for (operation, action) in membership_actions(user) {
                let (result, out) =
                    run_membership(&action, crate::types::OutputFormat::Json, dry_run).await;
                let error = result.unwrap_err();
                assert_eq!(error.exit_code(), 7, "{operation} {user:?}");
                assert!(error.to_string().contains("user identifier"), "{error}");
                assert_eq!(out, "");
            }
        }
    }
}
