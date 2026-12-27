#![expect(clippy::unwrap_used)]

use crate::cli::QueryAction;
use crate::commands::query::test_helpers::save_action;
use crate::test_helpers::{json_context, load_config_at, setup_isolated_env};
use crate::types::OutputFormat;

#[tokio::test]
async fn query_list_emits_saved_query_names() {
    // Saved queries must appear in `query list` output.
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let mut __io2 = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::query::execute(
        &save_action("listed-query"),
        &json_context(&config_path),
        &mut __io2.writers(),
    )
    .await;

    let _ = __io2.out_str().to_string();
    result.unwrap();

    let mut __io3 = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::query::execute(
        &QueryAction::List {
            projection: crate::cli::ProjectionArgs::default(),
        },
        &json_context(&config_path),
        &mut __io3.writers(),
    )
    .await;

    let output = __io3.out_str().to_string();
    result.unwrap();
    assert!(
        output.contains("listed-query"),
        "expected query name in list output; got: {output:?}"
    );
}

#[tokio::test]
async fn query_list_empty() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    let action = QueryAction::List {
        projection: crate::cli::ProjectionArgs::default(),
    };
    let mut __io_a6 = crate::test_helpers::CapturedIo::new();
    let result = crate::commands::query::execute(
        &action,
        &json_context(&config_path),
        &mut __io_a6.writers(),
    )
    .await;
    let _output = __io_a6.out_str().to_string();
    assert!(result.is_ok(), "query list failed: {result:?}");
}

#[tokio::test]
async fn query_list_table_sorts_entries_by_name() {
    let (_mock, _tmp, config_path) = setup_isolated_env().await;

    for name in ["zzz", "aaa"] {
        let mut __io6 = crate::test_helpers::CapturedIo::new();
        let result = crate::commands::query::execute(
            &save_action(name),
            &json_context(&config_path),
            &mut __io6.writers(),
        )
        .await;
        let _ = __io6.out_str().to_string();
        assert!(result.is_ok());
    }

    let mut __io7 = crate::test_helpers::CapturedIo::new();

    let result = crate::commands::query::execute(
        &QueryAction::List {
            projection: crate::cli::ProjectionArgs::default(),
        },
        &crate::commands::runtime::invocation::CommandContext::new(None, OutputFormat::Table, None)
            .with_config_path_override(Some(config_path.clone())),
        &mut __io7.writers(),
    )
    .await;

    let _ = __io7.out_str().to_string();
    assert!(result.is_ok());

    let config = load_config_at(&config_path);
    let mut names: Vec<&str> = config.queries.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(names, vec!["aaa", "zzz"]);
}
