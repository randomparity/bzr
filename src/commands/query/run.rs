use crate::commands::runtime::invocation::context::InferredServer;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::search::execution::{
    FieldPreflight, SearchColumns, SearchExecutionPlan,
};
use crate::commands::runtime::search::fields::canonical_field_list;
use crate::commands::runtime::search::policy::ensure_no_paging_with_count;
use crate::config::Config;
use crate::error::Result;
use crate::output::writers::Writers;

pub(super) async fn handle(
    args: &crate::cli::RunArgs,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    let format = ctx.format();
    let crate::cli::RunArgs {
        name,
        limit,
        count,
        field_args:
            crate::cli::FieldArgs {
                fields,
                exclude_fields,
            },
        created_since,
        changed_since,
        filters: _,
        actor_filters: _,
        sort_args,
        page_args: crate::cli::PageArgs { offset, paginate },
    } = args;

    ensure_no_paging_with_count(*count, *offset, *paginate)?;

    let creation_time_override =
        crate::validation::parse_optional_date(created_since.as_deref(), "--created-since")?;
    let last_change_time_override =
        crate::validation::parse_optional_date(changed_since.as_deref(), "--changed-since")?;

    let config = Config::load_at(ctx.config_path_override())?;
    let saved = config
        .queries
        .get(name.as_str())
        .ok_or_else(|| crate::commands::runtime::saved::missing("query", name))?;

    let run_ctx = ctx.with_server_selection(
        saved.server.as_deref(),
        InferredServer::SavedQuery(name.clone()),
    );

    let mut params = saved.to_search_params();
    let mut overrides = args.filter_overrides();
    overrides.limit = *limit;
    overrides.fields = fields.as_deref();
    overrides.exclude_fields = exclude_fields.as_deref();
    overrides.creation_time = creation_time_override.as_deref();
    overrides.last_change_time = last_change_time_override.as_deref();
    params.apply_overrides(overrides);
    params.include_fields = canonical_field_list(params.include_fields.as_deref());
    params.exclude_fields = canonical_field_list(params.exclude_fields.as_deref());
    // Canonicalize saved-query/URL paging keys, then let CLI/typed values win,
    // so requests never carry duplicate limit or offset parameters.
    crate::commands::runtime::search::paging::resolve_page_window(&mut params, *offset);
    // Result ordering: an explicit `--sort` overrides the saved order; absent
    // both, default to a stable `bug_id` so runs are deterministic, unless the
    // saved query (e.g. from a URL) already carries an `order` raw param.
    if sort_args.sort.is_some() {
        params.order = Some(crate::validation::build_order(
            sort_args.sort.as_deref(),
            sort_args.order,
        ));
    } else if params.order.is_none() && !params.raw_params.iter().any(|(k, _)| k == "order") {
        params.order = Some(crate::validation::build_order(None, sort_args.order));
    }

    // Source columns from the resolved params (saved-query fields + CLI
    // overrides), not the raw flags, so a stored field selection is honored.
    let columns = SearchColumns::from_params(&params);
    let client = crate::commands::runtime::shared::connect_and_configure(&run_ctx).await?;
    crate::commands::runtime::search::execution::execute(
        SearchExecutionPlan {
            client: &client,
            params,
            columns,
            count: *count,
            paginate: *paginate,
            offset: *offset,
            field_preflight: FieldPreflight::Validate,
            save: None,
        },
        ctx,
        format,
        w,
    )
    .await
    .map_err(|mut error| {
        if let crate::error::BzrError::InputValidation { field, .. } = &mut error {
            for (flag, explicit) in [
                ("--limit", limit.is_some()),
                ("--fields", fields.is_some()),
                ("--exclude-fields", exclude_fields.is_some()),
            ] {
                if field.as_deref() == Some(flag) && !explicit {
                    *field = None;
                    break;
                }
            }
        }
        error
    })
}

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
