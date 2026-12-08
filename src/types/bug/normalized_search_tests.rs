#![expect(clippy::unwrap_used)]

use super::*;
use crate::error::BzrError;
use crate::types::bug::MatchType;

// ── force_id_fields (F1) ─────────────────────────────────────────

#[test]
fn force_id_fields_prepends_id_to_idless_include() {
    let (inc, exc) = force_id_fields(Some("summary,status"), None);
    assert_eq!(inc.as_deref(), Some("id,summary,status"));
    assert_eq!(exc, None);
}

#[test]
fn force_id_fields_leaves_include_with_id_unchanged() {
    let (inc, _) = force_id_fields(Some("summary,id,status"), None);
    assert_eq!(inc.as_deref(), Some("summary,id,status"));
}

#[test]
fn force_id_fields_matches_id_case_insensitively() {
    let (inc, _) = force_id_fields(Some("summary,ID"), None);
    assert_eq!(inc.as_deref(), Some("summary,ID"));
}

#[test]
fn force_id_fields_trims_tokens_when_detecting_id() {
    let (inc, _) = force_id_fields(Some(" id , summary "), None);
    assert_eq!(inc.as_deref(), Some(" id , summary "));
}

#[test]
fn force_id_fields_include_none_stays_none() {
    let (inc, _) = force_id_fields(None, None);
    assert_eq!(inc, None);
}

#[test]
fn force_id_fields_strips_id_from_exclude() {
    let (_, exc) = force_id_fields(None, Some("id,status"));
    assert_eq!(exc.as_deref(), Some("status"));
}

#[test]
fn force_id_fields_exclude_only_id_becomes_none() {
    let (_, exc) = force_id_fields(None, Some("id"));
    assert_eq!(exc, None);
}

#[test]
fn force_id_fields_exclude_without_id_unchanged() {
    let (_, exc) = force_id_fields(None, Some("status,priority"));
    assert_eq!(exc.as_deref(), Some("status,priority"));
}

// ── search predicates ────────────────────────────────────────────

#[test]
fn has_negated_filters_detects_negation() {
    let params = SearchParams {
        status: vec!["!CLOSED".into()],
        ..Default::default()
    };
    assert!(has_negated_filters(&params));
}

#[test]
fn has_negated_filters_false_for_positive_only() {
    let params = SearchParams {
        status: vec!["NEW".into()],
        ..Default::default()
    };
    assert!(!has_negated_filters(&params));
}

#[test]
fn has_raw_boolean_chart_params_detects_f1() {
    let params = SearchParams {
        raw_params: vec![
            ("f1".into(), "qa_contact".into()),
            ("o1".into(), "equals".into()),
            ("v1".into(), "user@example.com".into()),
        ],
        ..Default::default()
    };
    assert!(has_raw_boolean_chart_params(&params));
}

#[test]
fn has_raw_boolean_chart_params_false_for_non_chart() {
    let params = SearchParams {
        raw_params: vec![("product".into(), "Firefox".into())],
        ..Default::default()
    };
    assert!(!has_raw_boolean_chart_params(&params));
}

#[test]
fn has_raw_boolean_chart_params_false_for_empty() {
    let params = SearchParams::default();
    assert!(!has_raw_boolean_chart_params(&params));
}

#[test]
fn has_raw_boolean_chart_params_false_for_non_chart_letter_with_digit() {
    // "a1" matches the "letter+digit" shape but the prefix is not
    // f/o/v — must not be treated as a boolean chart parameter.
    let params = SearchParams {
        raw_params: vec![("a1".into(), "value".into())],
        ..Default::default()
    };
    assert!(!has_raw_boolean_chart_params(&params));
}

// ── NormalizedBugSearch ─────────────────────────────────────────

/// The shared fixture: a positive filter, a negated filter on a field that
/// precedes an explicit match-type field in `FIELD_MAPPINGS`, and an order.
fn mixed_chart_params() -> SearchParams {
    SearchParams {
        product: vec!["P".into()],
        status: vec!["!CLOSED".into()],
        whiteboard: vec!["wip".into()],
        whiteboard_type: Some(MatchType::Substring),
        order: Some("bug_id".into()),
        ..Default::default()
    }
}

fn chart(field: &'static str, operator: &'static str, value: &'static str) -> ChartTerm<'static> {
    ChartTerm {
        field,
        operator,
        value,
    }
}

#[test]
fn charts_put_explicit_match_types_before_negations() {
    let params = mixed_chart_params();
    let search = NormalizedBugSearch::new(&params).unwrap();
    assert_eq!(
        search.charts,
        vec![
            chart("status_whiteboard", "substring", "wip"),
            chart("bug_status", "notequals", "CLOSED"),
        ]
    );
}

#[test]
fn charts_use_each_field_negation_operator() {
    let params = SearchParams {
        product: vec!["!Bad".into(), "!Worse".into()],
        assigned_to: vec!["!bot".into()],
        url: vec!["!github.com".into()],
        ..Default::default()
    };
    let search = NormalizedBugSearch::new(&params).unwrap();
    assert_eq!(
        search.charts,
        vec![
            chart("product", "notequals", "Bad"),
            chart("product", "notequals", "Worse"),
            chart("assigned_to", "nowordssubstr", "bot"),
            chart("bug_file_loc", "notsubstring", "github.com"),
        ]
    );
}

#[test]
fn positive_filters_group_per_field() {
    let params = SearchParams {
        status: vec!["NEW".into(), "!CLOSED".into(), "ASSIGNED".into()],
        product: vec!["P".into()],
        whiteboard: vec!["wip".into()],
        whiteboard_type: Some(MatchType::Equals),
        ..Default::default()
    };
    let search = NormalizedBugSearch::new(&params).unwrap();
    assert_eq!(
        search.positive,
        vec![
            PositiveFilter {
                key: "product",
                values: vec!["P"],
            },
            PositiveFilter {
                key: "status",
                values: vec!["NEW", "ASSIGNED"],
            },
        ]
    );
}

#[test]
fn scalar_filters_exclude_quicksearch_and_order() {
    let params = SearchParams {
        cc: Some("cc@example.com".into()),
        alias: Some("al".into()),
        summary: Some("crash".into()),
        quicksearch: Some("qs".into()),
        saved_search: Some("Mine".into()),
        creation_time: Some("2026-01-01T00:00:00Z".into()),
        last_change_time: Some("2026-02-01T00:00:00Z".into()),
        order: Some("bug_id".into()),
        ..Default::default()
    };
    let search = NormalizedBugSearch::new(&params).unwrap();
    assert_eq!(
        search.scalar_filters,
        vec![
            ("cc", "cc@example.com"),
            ("alias", "al"),
            ("summary", "crash"),
            ("savedsearch", "Mine"),
            ("creation_time", "2026-01-01T00:00:00Z"),
            ("last_change_time", "2026-02-01T00:00:00Z"),
        ]
    );
    assert_eq!(search.quicksearch, Some("qs"));
    assert_eq!(search.order, Some("bug_id"));
}

#[test]
fn include_fields_defaults_and_forces_id() {
    let defaulted = SearchParams::default();
    let search = NormalizedBugSearch::new(&defaulted).unwrap();
    assert_eq!(search.include_fields, BUG_SEARCH_DEFAULT_FIELDS);
    assert_eq!(search.exclude_fields, None);

    let idless = SearchParams {
        include_fields: Some("summary".into()),
        ..Default::default()
    };
    let search = NormalizedBugSearch::new(&idless).unwrap();
    assert_eq!(search.include_fields, "id,summary");
}

#[test]
fn exclude_fields_drop_id() {
    let params = SearchParams {
        exclude_fields: Some("id,cc".into()),
        ..Default::default()
    };
    let search = NormalizedBugSearch::new(&params).unwrap();
    assert_eq!(search.exclude_fields.as_deref(), Some("cc"));
}

#[test]
fn pass_through_scalars_and_predicates_follow_params() {
    let params = SearchParams {
        id: vec![7, 9],
        limit: Some(5),
        offset: Some(10),
        sharer_id: Some(3),
        product: vec!["P".into()],
        raw_params: vec![("quicksearch".into(), "x".into())],
        ..Default::default()
    };
    let search = NormalizedBugSearch::new(&params).unwrap();
    assert_eq!(search.ids, &[7, 9]);
    assert_eq!(
        (search.limit, search.offset, search.sharer_id),
        (Some(5), Some(10), Some(3))
    );
    assert_eq!(search.raw_params, params.raw_params.as_slice());
    assert!(search.has_quicksearch());
    assert!(search.has_structured_filters());

    let summary_only = SearchParams {
        summary: Some("crash".into()),
        ..Default::default()
    };
    let search = NormalizedBugSearch::new(&summary_only).unwrap();
    assert!(!search.has_quicksearch());
    assert!(!search.has_structured_filters());
}

fn validation_error(params: &SearchParams) -> String {
    let err = NormalizedBugSearch::new(params).unwrap_err();
    assert!(matches!(err, BzrError::InputValidation { .. }), "{err:?}");
    err.to_string()
}

#[test]
fn rejects_negation_with_explicit_match_type() {
    let params = SearchParams {
        whiteboard: vec!["!exact".into()],
        whiteboard_type: Some(MatchType::Equals),
        ..Default::default()
    };
    let message = validation_error(&params);
    assert!(
        message.contains("--status-whiteboard-type cannot be combined with negated value '!exact'")
    );
}

#[test]
fn rejects_zero_word_role_negation() {
    let params = SearchParams {
        assigned_to: vec!["! ,".into()],
        ..Default::default()
    };
    let message = validation_error(&params);
    assert!(message.contains("--assignee negation '! ,' must contain a role substring after '!'"));
}

#[test]
fn rejects_negation_with_raw_boolean_chart() {
    let params = SearchParams {
        status: vec!["!CLOSED".into()],
        raw_params: vec![("f1".into(), "qa_contact".into())],
        ..Default::default()
    };
    let message = validation_error(&params);
    assert!(message.contains("cannot combine negated filters"));
}
