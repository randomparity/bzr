use std::collections::BTreeMap;

use crate::error::{BzrError, Result};
use crate::types::bug::{Bug, DuplicateCandidate, ExternalBugMutation, NormalizedBugSearch};
use crate::xmlrpc::protocol::Value;
use crate::xmlrpc::protocol::XmlRpcClient;
use crate::xmlrpc::resources::mappers::{
    get_datetime_str, get_flags, get_int_array, get_nonempty_str, get_optional_string_list,
    get_str, get_str_array, get_u64, require_u64, xmlrpc_id, xmlrpc_value_to_json,
    EXPECTED_STRUCT_RESPONSE,
};

fn duplicate_error(method: &'static str, mut error: BzrError) -> BzrError {
    if matches!(
        error.underlying(),
        BzrError::HttpStatus {
            status: 404 | 405 | 410,
            ..
        } | BzrError::Api { code: -32601, .. }
    ) {
        *error.underlying_mut() = BzrError::UnsupportedServerCapability {
            capability: method.into(),
            status: crate::error::CAPABILITY_ABSENT,
            operation: "bug possible-duplicates".into(),
            detail: format!(
                "XML-RPC duplicate lookup unavailable. Check server support and endpoint. {error}"
            ),
        };
    }
    error
}

fn complete_rows<'a>(response: &'a Value, operation: &str) -> Result<&'a [Value]> {
    let fields = response
        .as_struct()
        .ok_or_else(|| BzrError::XmlRpc(EXPECTED_STRUCT_RESPONSE.into()))?;
    if !matches!(fields.get("error"), None | Some(Value::Bool(false)))
        || fields
            .get("faults")
            .is_some_and(|v| !matches!(v.as_array(), Some([])))
    {
        return Err(BzrError::XmlRpc(format!(
            "{operation} returned errors alongside data"
        )));
    }
    fields
        .get("bugs")
        .and_then(Value::as_array)
        .ok_or_else(|| BzrError::XmlRpc(format!("{operation} requires a bugs array")))
}

fn duplicate_record(row: &Value) -> Result<&BTreeMap<String, Value>> {
    row.as_struct()
        .ok_or_else(|| BzrError::XmlRpc("expected a bug record".into()))
}

fn required_text(row: &BTreeMap<String, Value>, key: &str) -> Result<String> {
    get_str(row, key)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| BzrError::XmlRpc(format!("duplicate lookup requires nonblank {key}")))
}

fn duplicate_candidate(row: &Value) -> Result<DuplicateCandidate> {
    let row = duplicate_record(row)?;
    Ok(DuplicateCandidate {
        id: get_u64(row, "id")
            .filter(|&id| id > 0)
            .ok_or_else(|| BzrError::XmlRpc("expected a positive candidate ID".into()))?,
        summary: required_text(row, "summary")?,
        status: required_text(row, "status")?,
        resolution: get_str(row, "resolution")
            .ok_or_else(|| BzrError::XmlRpc("expected a candidate resolution string".into()))?,
    })
}

impl XmlRpcClient {
    pub(crate) async fn duplicate_summary(&self, id: u64) -> Result<String> {
        const METHOD: &str = "Bug.get";
        let mut params = BTreeMap::new();
        params.insert("ids".into(), Value::Array(vec![xmlrpc_id(id, "bug ID")?]));
        add_field_lists(&mut params, Some("id,summary"), None);
        let response = self
            .call_complete(METHOD, params)
            .await
            .map_err(|error| duplicate_error(METHOD, error))?;
        match complete_rows(&response, "duplicate lookup")? {
            [] => Err(BzrError::NotFound {
                resource: "bug",
                id: id.to_string(),
            }),
            [row] => {
                let bug = duplicate_record(row)?;
                if get_u64(bug, "id") != Some(id) {
                    return Err(BzrError::XmlRpc(
                        "Bug.get returned an unexpected bug ID".into(),
                    ));
                }
                required_text(bug, "summary")
            }
            _ => Err(BzrError::XmlRpc(
                "Bug.get returned multiple source bugs".into(),
            )),
        }
    }

    pub(crate) async fn possible_duplicates(
        &self,
        summary: &str,
        product: Option<&str>,
    ) -> Result<Vec<DuplicateCandidate>> {
        const METHOD: &str = "Bug.possible_duplicates";
        let mut params = BTreeMap::new();
        params.insert("summary".into(), Value::from(summary));
        // Bugzilla filters matching reports before following their duplicate links.
        if let Some(name) = product {
            params.insert("products".into(), Value::Array(vec![Value::from(name)]));
        }
        add_field_lists(&mut params, Some("id,summary,status,resolution"), None);
        let response = self
            .call_complete(METHOD, params)
            .await
            .map_err(|error| duplicate_error(METHOD, error))?;
        complete_rows(&response, "duplicate lookup")?
            .iter()
            .map(duplicate_candidate)
            .collect()
    }

    pub async fn add_external_bug(&self, mutation: ExternalBugMutation<'_>) -> Result<()> {
        let status = mutation
            .status
            .ok_or_else(|| BzrError::input("ExternalBugs add requires a status".into()))?;
        let description = mutation
            .description
            .ok_or_else(|| BzrError::input("ExternalBugs add requires a description".into()))?;
        let mut external_bug = BTreeMap::new();
        external_bug.insert(
            "ext_type_id".into(),
            xmlrpc_id(mutation.tracker_id, "external tracker ID")?,
        );
        external_bug.insert("ext_bz_bug_id".into(), Value::from(mutation.external_id));
        external_bug.insert("ext_status".into(), Value::from(status));
        external_bug.insert("ext_description".into(), Value::from(description));
        let mut params = BTreeMap::new();
        params.insert(
            "bug_ids".into(),
            Value::Array(vec![xmlrpc_id(mutation.bug_id, "bug ID")?]),
        );
        params.insert(
            "external_bugs".into(),
            Value::Array(vec![Value::Struct(external_bug)]),
        );
        self.call("ExternalBugs.add_external_bug", params).await?;
        Ok(())
    }

    pub async fn update_external_bug(&self, mutation: ExternalBugMutation<'_>) -> Result<()> {
        self.mutate_external_bug("ExternalBugs.update_external_bug", mutation)
            .await
    }

    pub async fn remove_external_bug(&self, mutation: ExternalBugMutation<'_>) -> Result<()> {
        self.mutate_external_bug("ExternalBugs.remove_external_bug", mutation)
            .await
    }

    async fn mutate_external_bug(
        &self,
        method: &str,
        mutation: ExternalBugMutation<'_>,
    ) -> Result<()> {
        let mut params = BTreeMap::new();
        params.insert(
            "bug_ids".into(),
            Value::Array(vec![xmlrpc_id(mutation.bug_id, "bug ID")?]),
        );
        params.insert(
            "ext_type_id".into(),
            xmlrpc_id(mutation.tracker_id, "external tracker ID")?,
        );
        params.insert(
            "ext_bz_bug_id".into(),
            Value::Array(vec![Value::from(mutation.external_id)]),
        );
        if let Some(status) = mutation.status {
            let description = mutation.description.ok_or_else(|| {
                BzrError::input("ExternalBugs update requires a description".into())
            })?;
            params.insert("ext_status".into(), Value::from(status));
            params.insert("ext_description".into(), Value::from(description));
        }
        self.call(method, params).await?;
        Ok(())
    }

    pub async fn update_bug_tags(&self, id: u64, add: &[String], remove: &[String]) -> Result<()> {
        let mut params = BTreeMap::new();
        params.insert("ids".into(), Value::Array(vec![xmlrpc_id(id, "bug ID")?]));
        let mut tags = BTreeMap::new();
        tags.insert(
            "add".into(),
            Value::Array(add.iter().map(|tag| Value::from(tag.as_str())).collect()),
        );
        tags.insert(
            "remove".into(),
            Value::Array(remove.iter().map(|tag| Value::from(tag.as_str())).collect()),
        );
        params.insert("tags".into(), Value::Struct(tags));
        self.call("Bug.update_tags", params).await?;
        Ok(())
    }

    pub async fn search_bugs(&self, search: &NormalizedBugSearch<'_>) -> Result<Vec<Bug>> {
        let result = self
            .call("Bug.search", Self::search_params(search)?)
            .await?;
        extract_bugs(&result)
    }

    pub(crate) async fn complete_search_page(
        &self,
        search: &NormalizedBugSearch<'_>,
    ) -> Result<Vec<Bug>> {
        let result = self
            .call_complete("Bug.search", Self::search_params(search)?)
            .await?;
        complete_rows(&result, "Bug.search")?
            .iter()
            .map(value_to_bug)
            .collect()
    }

    fn search_params(search: &NormalizedBugSearch<'_>) -> Result<BTreeMap<String, Value>> {
        if search.has_quicksearch() {
            return Err(BzrError::input(
                "quicksearch requires REST API; use --api rest".into(),
            ));
        }
        let mut rpc_params = BTreeMap::new();
        for filter in &search.positive {
            let values = filter
                .values
                .iter()
                .map(|value| Value::from(*value))
                .collect();
            rpc_params.insert(filter.key.into(), Value::Array(values));
        }
        for (term, n) in search.charts.iter().zip(1u32..) {
            rpc_params.insert(format!("f{n}"), Value::from(term.field));
            rpc_params.insert(format!("o{n}"), Value::from(term.operator));
            rpc_params.insert(format!("v{n}"), Value::from(term.value));
        }
        for &(key, value) in &search.scalar_filters {
            rpc_params.insert(key.into(), Value::from(value));
        }
        if let Some(order) = search.order {
            rpc_params.insert("order".into(), Value::from(order));
        }
        if !search.ids.is_empty() {
            let ids: Vec<Value> = search
                .ids
                .iter()
                .map(|id| xmlrpc_id(*id, "bug ID"))
                .collect::<Result<_>>()?;
            // `Bug.search` ignores `ids`, the name `Bug.get` takes, and would match any bug.
            rpc_params.insert("id".into(), Value::Array(ids));
        }
        if let Some(limit) = search.limit {
            rpc_params.insert("limit".into(), Value::Int(i64::from(limit)));
        }
        if let Some(offset) = search.offset {
            rpc_params.insert("offset".into(), Value::Int(i64::from(offset)));
        }
        if let Some(sharer_id) = search.sharer_id {
            rpc_params.insert("sharer_id".into(), xmlrpc_id(sharer_id, "sharer ID")?);
        }
        add_field_lists(
            &mut rpc_params,
            Some(&search.include_fields),
            search.exclude_fields.as_deref(),
        );

        Ok(rpc_params)
    }

    pub async fn get_bug(
        &self,
        id: &str,
        include_fields: Option<&str>,
        exclude_fields: Option<&str>,
    ) -> Result<Bug> {
        let mut rpc_params = BTreeMap::new();

        // Try parsing as integer ID first, fall back to alias.
        // Both must be wrapped in an array — Bugzilla XML-RPC requires
        // ids to always be an array, even for aliases.
        if let Ok(numeric_id) = id.parse::<i64>() {
            rpc_params.insert("ids".into(), Value::Array(vec![Value::Int(numeric_id)]));
        } else {
            rpc_params.insert("ids".into(), Value::Array(vec![Value::from(id)]));
        }
        add_field_lists(&mut rpc_params, include_fields, exclude_fields);

        let result = self.call("Bug.get", rpc_params).await?;
        let mut bugs = extract_bugs(&result)?;
        if bugs.is_empty() {
            return Err(BzrError::NotFound {
                resource: "bug",
                id: id.to_string(),
            });
        }
        Ok(bugs.swap_remove(0))
    }
}

/// Insert `include_fields`/`exclude_fields` as XML-RPC arrays; Bugzilla's
/// XML-RPC API requires arrays where REST accepts comma-separated strings.
fn add_field_lists(
    rpc_params: &mut BTreeMap<String, Value>,
    include_fields: Option<&str>,
    exclude_fields: Option<&str>,
) {
    let lists = [
        ("include_fields", include_fields),
        ("exclude_fields", exclude_fields),
    ];
    for (key, list) in lists {
        if let Some(list) = list {
            let fields = list
                .split(',')
                .map(|field| Value::from(field.trim()))
                .collect();
            rpc_params.insert(key.into(), Value::Array(fields));
        }
    }
}

fn extract_bugs(response: &Value) -> Result<Vec<Bug>> {
    let top = response
        .as_struct()
        .ok_or_else(|| BzrError::XmlRpc(EXPECTED_STRUCT_RESPONSE.into()))?;

    let Some(bugs_val) = top.get("bugs") else {
        return Ok(Vec::new());
    };

    let bugs_arr = bugs_val
        .as_array()
        .ok_or_else(|| BzrError::XmlRpc("expected bugs array".into()))?;

    let mut bugs = Vec::with_capacity(bugs_arr.len());
    for bug_val in bugs_arr {
        bugs.push(value_to_bug(bug_val)?);
    }
    Ok(bugs)
}

fn value_to_bug(val: &Value) -> Result<Bug> {
    let m = val
        .as_struct()
        .ok_or_else(|| BzrError::XmlRpc("expected struct for bug".into()))?;
    let groups = match m.get("groups") {
        None => Vec::new(),
        Some(Value::Array(values)) => values
            .iter()
            .enumerate()
            .map(|(index, value)| match value {
                Value::String(group) => Ok(group.clone()),
                _ => Err(BzrError::XmlRpc(format!(
                    "bug groups element {index} has unexpected XML-RPC type"
                ))),
            })
            .collect::<Result<Vec<_>>>()?,
        Some(_) => {
            return Err(BzrError::XmlRpc(
                "bug groups field has unexpected XML-RPC type".into(),
            ));
        }
    };
    let optional_time = |key| match m.get(key) {
        None => Ok(None),
        Some(Value::Double(value)) if value.is_finite() => Ok(Some(*value)),
        Some(_) => Err(BzrError::XmlRpc(format!(
            "bug {key} field has unexpected XML-RPC type"
        ))),
    };

    Ok(Bug {
        id: require_u64(m, "id", "bug")?,
        summary: get_str(m, "summary"),
        status: get_str(m, "status"),
        resolution: get_nonempty_str(m, "resolution"),
        dupe_of: get_u64(m, "dupe_of"),
        deadline: get_nonempty_str(m, "deadline"),
        product: get_nonempty_str(m, "product"),
        component: get_optional_string_list(m, "component")?,
        version: get_optional_string_list(m, "version")?,
        assigned_to: get_nonempty_str(m, "assigned_to"),
        qa_contact: get_nonempty_str(m, "qa_contact"),
        priority: get_nonempty_str(m, "priority"),
        severity: get_nonempty_str(m, "severity"),
        creation_time: get_datetime_str(m, "creation_time"),
        last_change_time: get_datetime_str(m, "last_change_time"),
        creator: get_nonempty_str(m, "creator"),
        url: get_nonempty_str(m, "url"),
        whiteboard: get_nonempty_str(m, "whiteboard"),
        keywords: get_str_array(m, "keywords"),
        alias: get_str_array(m, "alias"),
        see_also: get_str_array(m, "see_also"),
        tags: get_str_array(m, "tags"),
        blocks: get_int_array(m, "blocks"),
        depends_on: get_int_array(m, "depends_on"),
        cc: get_str_array(m, "cc"),
        op_sys: get_nonempty_str(m, "op_sys"),
        platform: get_nonempty_str(m, "platform"),
        target_milestone: get_nonempty_str(m, "target_milestone"),
        groups,
        estimated_time: optional_time("estimated_time")?,
        remaining_time: optional_time("remaining_time")?,
        flags: get_flags(m, "flags"),
        custom_fields: custom_fields_from_xmlrpc(m),
    })
}

fn custom_fields_from_xmlrpc(m: &BTreeMap<String, Value>) -> BTreeMap<String, serde_json::Value> {
    m.iter()
        .filter(|(name, _)| crate::types::bug::is_dynamic_bug_field(name))
        .map(|(name, value)| (name.clone(), xmlrpc_value_to_json(value)))
        .collect()
}

#[cfg(test)]
#[path = "bug_tests.rs"]
mod tests;
