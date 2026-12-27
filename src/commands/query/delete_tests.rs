#![expect(clippy::unwrap_used)]

use crate::cli::{DeleteArgs, QueryAction, ShowArgs};
use crate::commands::query::test_helpers::product_save_action;
use crate::test_helpers::{json_context, setup_isolated_env};

#[tokio::test]
async fn query_delete_unknown_errors() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let action = QueryAction::Delete(DeleteArgs {
        name: "nonexistent".into(),
    });
    let result = crate::commands::query::execute(
        &action,
        &json_context(&config_path),
        &mut __cap_io.writers(),
    )
    .await;
    assert!(result.is_err(), "deleting unknown query should fail");
    let err = result.unwrap_err().to_string();
    assert!(
        err.contains("not found"),
        "expected not-found error, got: {err}"
    );
}

#[tokio::test]
async fn query_delete_removes_saved_query() {
    let mut __cap_io = crate::test_helpers::CapturedIo::new();
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let save_action = product_save_action("delete-me", "Firefox", 1);
    let mut __io_a12 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::query::execute(
        &save_action,
        &json_context(&config_path),
        &mut __io_a12.writers(),
    )
    .await;
    let _ = __io_a12.out_str().to_string();
    assert!(result.is_ok());

    let delete_action = QueryAction::Delete(DeleteArgs {
        name: "delete-me".into(),
    });
    let mut __io5 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::query::execute(
        &delete_action,
        &json_context(&config_path),
        &mut __io5.writers(),
    )
    .await;
    let output = __io5.out_str().to_string();
    assert!(result.is_ok());
    let parsed = crate::test_helpers::json_envelope_data(&output);
    assert_eq!(parsed["action"], "deleted");

    let show_action = QueryAction::Show(ShowArgs {
        name: "delete-me".into(),
        projection: crate::cli::ProjectionArgs::default(),
    });
    let err = crate::commands::query::execute(
        &show_action,
        &json_context(&config_path),
        &mut __cap_io.writers(),
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("not found"));
}
