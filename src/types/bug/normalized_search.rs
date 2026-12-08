//! Transport-neutral `Bug.search` request, validated and compiled once (#1053).
//!
//! The REST and XML-RPC adapters only serialize a [`NormalizedBugSearch`];
//! neither validates nor re-derives filters from [`SearchParams`], so filter
//! encoding and boolean-chart numbering cannot drift between transports.

use crate::error::{BzrError, Result};

use super::fields::BUG_SEARCH_DEFAULT_FIELDS;
use super::search::{partition_filters, SearchParams, FIELD_MAPPINGS};

/// One Bugzilla boolean-chart condition, sent as `fN`/`oN`/`vN`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ChartTerm<'a> {
    /// Bugzilla internal field name (`fN`).
    pub(crate) field: &'static str,
    /// Boolean-chart operator (`oN`).
    pub(crate) operator: &'static str,
    /// Operand (`vN`).
    pub(crate) value: &'a str,
}

/// Positive values of one multi-value filter, keyed by its `Bug.search` name.
/// REST repeats `key=value`; XML-RPC sends one array.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PositiveFilter<'a> {
    pub(crate) key: &'static str,
    pub(crate) values: Vec<&'a str>,
}

/// A validated `Bug.search` request. Built only by [`NormalizedBugSearch::new`].
#[derive(Debug)]
pub(crate) struct NormalizedBugSearch<'a> {
    /// Positive values of fields without an explicit match type, in
    /// `FIELD_MAPPINGS` order.
    pub(crate) positive: Vec<PositiveFilter<'a>>,
    /// Canonical chart order: explicit match-type charts, then negated charts,
    /// each in `FIELD_MAPPINGS` order. Term `i` (from 0) is sent as `f{i+1}`.
    pub(crate) charts: Vec<ChartTerm<'a>>,
    /// Scalar filters both transports send, in wire order.
    pub(crate) scalar_filters: Vec<(&'static str, &'a str)>,
    /// Include list with `id` forced, or the search default.
    pub(crate) include_fields: String,
    /// Exclude list with `id` removed; `None` when nothing remains.
    pub(crate) exclude_fields: Option<String>,
    pub(crate) ids: &'a [u64],
    pub(crate) limit: Option<u32>,
    pub(crate) offset: Option<u32>,
    pub(crate) sharer_id: Option<u64>,
    /// Sent by REST only; quicksearch never goes through XML-RPC (#1105).
    pub(crate) quicksearch: Option<&'a str>,
    /// Comma-separated `Bug.search` sort terms; both transports send it.
    pub(crate) order: Option<&'a str>,
    /// URL-imported parameters; REST sends them verbatim.
    pub(crate) raw_params: &'a [(String, String)],
    has_quicksearch: bool,
    has_structured_filters: bool,
}

impl<'a> NormalizedBugSearch<'a> {
    /// Validate `params` and compile it into the transport-neutral form.
    pub(crate) fn new(params: &'a SearchParams) -> Result<Self> {
        validate(params)?;
        let (include, exclude) = force_id_fields(
            params.include_fields.as_deref(),
            params.exclude_fields.as_deref(),
        );
        Ok(Self {
            positive: positive_filters(params),
            charts: chart_terms(params),
            scalar_filters: scalar_filters(params),
            include_fields: include.unwrap_or_else(|| BUG_SEARCH_DEFAULT_FIELDS.to_owned()),
            exclude_fields: exclude,
            ids: &params.id,
            limit: params.limit,
            offset: params.offset,
            sharer_id: params.sharer_id,
            quicksearch: params.quicksearch.as_deref(),
            order: params.order.as_deref(),
            raw_params: &params.raw_params,
            has_quicksearch: params.has_quicksearch(),
            has_structured_filters: params.has_structured_filters(),
        })
    }

    /// See [`SearchParams::has_quicksearch`] (typed or URL-imported).
    pub(crate) const fn has_quicksearch(&self) -> bool {
        self.has_quicksearch
    }

    /// See [`SearchParams::has_structured_filters`].
    pub(crate) const fn has_structured_filters(&self) -> bool {
        self.has_structured_filters
    }
}

fn validate(params: &SearchParams) -> Result<()> {
    if let Some((flag, value)) = params.invalid_explicit_match_type() {
        return Err(BzrError::input(format!(
            "{flag} cannot be combined with negated value '{value}'; select a negating match type instead"
        )));
    }
    if let Some((flag, value)) = params.invalid_role_negation() {
        return Err(BzrError::input(format!(
            "{flag} negation '{value}' must contain a role substring after '!'"
        )));
    }
    if has_negated_filters(params) && has_raw_boolean_chart_params(params) {
        return Err(BzrError::input(
            "cannot combine negated filters (e.g. --status '!CLOSED') with a \
             URL-imported query containing boolean chart parameters; the chart \
             indices would collide"
                .into(),
        ));
    }
    Ok(())
}

fn positive_filters(params: &SearchParams) -> Vec<PositiveFilter<'_>> {
    FIELD_MAPPINGS
        .iter()
        .filter(|mapping| params.match_type_for(mapping.field).is_none())
        .filter_map(|mapping| {
            let (values, _) = partition_filters(params.get_field(mapping.field));
            (!values.is_empty()).then_some(PositiveFilter {
                key: mapping.struct_field,
                values,
            })
        })
        .collect()
}

fn chart_terms(params: &SearchParams) -> Vec<ChartTerm<'_>> {
    let explicit = FIELD_MAPPINGS
        .iter()
        .filter_map(|mapping| Some((mapping, params.match_type_for(mapping.field)?)))
        .flat_map(|(mapping, match_type)| {
            params
                .get_field(mapping.field)
                .iter()
                .map(move |value| ChartTerm {
                    field: mapping.internal_name,
                    operator: match_type.as_str(),
                    value,
                })
        });
    let negated = FIELD_MAPPINGS.iter().flat_map(|mapping| {
        let (_, negated) = partition_filters(params.get_field(mapping.field));
        negated.into_iter().map(move |value| ChartTerm {
            field: mapping.internal_name,
            operator: mapping.negation_operator.as_str(),
            value,
        })
    });
    explicit.chain(negated).collect()
}

fn scalar_filters(params: &SearchParams) -> Vec<(&'static str, &str)> {
    [
        ("cc", &params.cc),
        ("alias", &params.alias),
        ("summary", &params.summary),
        ("savedsearch", &params.saved_search),
        ("creation_time", &params.creation_time),
        ("last_change_time", &params.last_change_time),
    ]
    .into_iter()
    .filter_map(|(key, value)| value.as_deref().map(|value| (key, value)))
    .collect()
}

/// Returns true if any multi-value filter field contains negated values (prefixed with `!`).
fn has_negated_filters(params: &SearchParams) -> bool {
    FIELD_MAPPINGS
        .iter()
        .any(|m| params.get_field(m.field).iter().any(|v| v.starts_with('!')))
}

/// Returns true if `raw_params` contains boolean chart parameters (`fN`, `oN`, `vN`
/// where N is a positive integer).
fn has_raw_boolean_chart_params(params: &SearchParams) -> bool {
    params.raw_params.iter().any(|(k, _)| {
        k.len() >= 2
            && matches!(k.as_bytes()[0], b'f' | b'o' | b'v')
            && k[1..].parse::<u32>().is_ok_and(|n| n >= 1)
    })
}

/// Ensure `id` is present in an include list and absent from an exclude list,
/// so the non-defaulted `Bug.id` always deserializes. `None` include is left
/// as-is (`NormalizedBugSearch::new` substitutes `BUG_SEARCH_DEFAULT_FIELDS`,
/// which leads with `id`). Returns owned strings only when a change is needed.
pub(crate) fn force_id_fields(
    include: Option<&str>,
    exclude: Option<&str>,
) -> (Option<String>, Option<String>) {
    let has_id = |list: &str| list.split(',').any(|t| t.trim().eq_ignore_ascii_case("id"));

    let include = include.map(|list| {
        if has_id(list) {
            list.to_string()
        } else {
            format!("id,{list}")
        }
    });

    let exclude = exclude.and_then(|list| {
        if !has_id(list) {
            return Some(list.to_string());
        }
        let kept: Vec<&str> = list
            .split(',')
            .filter(|t| !t.trim().eq_ignore_ascii_case("id"))
            .collect();
        if kept.is_empty() {
            None
        } else {
            Some(kept.join(","))
        }
    });

    (include, exclude)
}

#[cfg(test)]
#[path = "normalized_search_tests.rs"]
mod tests;
