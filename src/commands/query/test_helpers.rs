use crate::cli::{BugActorFilterArgs, BugFilterArgs, QueryAction, SaveArgs, SortArgs};

pub(super) fn save_action(name: &str) -> QueryAction {
    QueryAction::Save(SaveArgs {
        name: name.into(),
        from_url: None,
        search: None,
        filters: BugFilterArgs {
            product: vec!["Firefox".into()],
            status: vec!["NEW".into()],
            ..BugFilterArgs::default()
        },
        actor_filters: BugActorFilterArgs::default(),
        limit: Some(25),
        fields: None,
        exclude_fields: None,
        created_since: None,
        changed_since: None,
        sort_args: SortArgs::default(),
    })
}

/// Build a Save action for a single-product query with no status filters.
pub(super) fn product_save_action(name: &str, product: &str, limit: u32) -> QueryAction {
    QueryAction::Save(SaveArgs {
        name: name.into(),
        from_url: None,
        search: None,
        filters: BugFilterArgs {
            product: vec![product.into()],
            ..BugFilterArgs::default()
        },
        actor_filters: BugActorFilterArgs::default(),
        limit: Some(limit),
        fields: None,
        exclude_fields: None,
        created_since: None,
        changed_since: None,
        sort_args: SortArgs::default(),
    })
}

pub(super) fn empty_save_action(name: &str, search: Option<String>) -> QueryAction {
    QueryAction::Save(SaveArgs {
        name: name.into(),
        from_url: None,
        search,
        filters: BugFilterArgs::default(),
        actor_filters: BugActorFilterArgs::default(),
        limit: None,
        fields: None,
        exclude_fields: None,
        created_since: None,
        changed_since: None,
        sort_args: SortArgs::default(),
    })
}

pub(super) fn url_save_action(name: &str, url: String) -> QueryAction {
    QueryAction::Save(SaveArgs {
        name: name.into(),
        from_url: Some(url),
        search: None,
        filters: BugFilterArgs::default(),
        actor_filters: BugActorFilterArgs::default(),
        limit: None,
        fields: None,
        exclude_fields: None,
        created_since: None,
        changed_since: None,
        sort_args: SortArgs::default(),
    })
}
