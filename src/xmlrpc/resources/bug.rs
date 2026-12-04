use std::collections::BTreeMap;

use crate::error::{BzrError, Result};
use crate::types::bug::{
    partition_filters, Bug, ExternalBugMutation, SearchParams, BUG_SEARCH_DEFAULT_FIELDS,
    FIELD_MAPPINGS,
};
use crate::xmlrpc::protocol::Value;
use crate::xmlrpc::protocol::XmlRpcClient;
use crate::xmlrpc::resources::mappers::{
    get_datetime_str, get_flags, get_int_array, get_nonempty_str, get_optional_string_list,
    get_str, get_str_array, get_u64, require_u64, xmlrpc_id, xmlrpc_value_to_json,
    EXPECTED_STRUCT_RESPONSE,
};

impl XmlRpcClient {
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

    pub async fn search_bugs(&self, params: &SearchParams) -> Result<Vec<Bug>> {
        if params.has_quicksearch() {
            return Err(BzrError::input(
                "quicksearch requires REST API; use --api rest".into(),
            ));
        }
        validate_role_negations(params)?;
        let mut rpc_params = BTreeMap::new();

        // Multi-value Vec fields: positive values sent as XML-RPC arrays,
        // negated values sent as fN/oN/vN boolean chart params.
        add_vec_filters(&mut rpc_params, params);

        // Single-value Option fields
        let option_fields: &[(&str, &Option<String>)] = &[
            ("cc", &params.cc),
            ("alias", &params.alias),
            ("summary", &params.summary),
            ("savedsearch", &params.saved_search),
            ("creation_time", &params.creation_time),
            ("last_change_time", &params.last_change_time),
        ];
        for &(key, value) in option_fields {
            if let Some(ref v) = *value {
                rpc_params.insert(key.into(), Value::from(v.as_str()));
            }
        }

        if !params.id.is_empty() {
            let ids: Vec<Value> = params
                .id
                .iter()
                .map(|id| xmlrpc_id(*id, "bug ID"))
                .collect::<Result<_>>()?;
            rpc_params.insert("ids".into(), Value::Array(ids));
        }
        if let Some(limit) = params.limit {
            rpc_params.insert("limit".into(), Value::Int(i64::from(limit)));
        }
        if let Some(offset) = params.offset {
            rpc_params.insert("offset".into(), Value::Int(i64::from(offset)));
        }
        if let Some(sharer_id) = params.sharer_id {
            rpc_params.insert("sharer_id".into(), xmlrpc_id(sharer_id, "sharer ID")?);
        }
        add_field_lists(&mut rpc_params, params);

        let result = self.call("Bug.search", rpc_params).await?;
        extract_bugs(&result)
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
        if include_fields.is_some() || exclude_fields.is_some() {
            add_field_lists_for_get(&mut rpc_params, include_fields, exclude_fields);
        }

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

fn add_field_lists_for_get(
    rpc_params: &mut BTreeMap<String, Value>,
    include_fields: Option<&str>,
    exclude_fields: Option<&str>,
) {
    if let Some(include_fields) = include_fields {
        let fields = include_fields
            .split(',')
            .map(|field| Value::from(field.trim()))
            .collect();
        rpc_params.insert("include_fields".into(), Value::Array(fields));
    }
    if let Some(exclude_fields) = exclude_fields {
        let fields = exclude_fields
            .split(',')
            .map(|field| Value::from(field.trim()))
            .collect();
        rpc_params.insert("exclude_fields".into(), Value::Array(fields));
    }
}

fn validate_role_negations(params: &SearchParams) -> Result<()> {
    if let Some((flag, value)) = params.invalid_explicit_match_type() {
        return Err(BzrError::input(format!(
            "{flag} cannot be combined with negated value '{value}'; select a negating match type instead"
        )));
    }
    let Some((flag, value)) = params.invalid_role_negation() else {
        return Ok(());
    };
    Err(BzrError::input(format!(
        "{flag} negation '{value}' must contain a role substring after '!'"
    )))
}

fn add_vec_filters(rpc_params: &mut BTreeMap<String, Value>, params: &SearchParams) {
    let mut chart_idx = 1u32;
    for mapping in FIELD_MAPPINGS {
        let (positive, negated) = partition_filters(params.get_field(mapping.field));
        if let Some(match_type) = params.match_type_for(mapping.field) {
            for value in params.get_field(mapping.field) {
                rpc_params.insert(format!("f{chart_idx}"), Value::from(mapping.internal_name));
                rpc_params.insert(format!("o{chart_idx}"), Value::from(match_type.as_str()));
                rpc_params.insert(format!("v{chart_idx}"), Value::from(value.as_str()));
                chart_idx += 1;
            }
            continue;
        }
        if !positive.is_empty() {
            let arr: Vec<Value> = positive.iter().map(|v| Value::from(*v)).collect();
            rpc_params.insert(mapping.struct_field.into(), Value::Array(arr));
        }
        for v in negated {
            rpc_params.insert(format!("f{chart_idx}"), Value::from(mapping.internal_name));
            rpc_params.insert(
                format!("o{chart_idx}"),
                Value::from(mapping.negation_operator.as_str()),
            );
            rpc_params.insert(format!("v{chart_idx}"), Value::from(v));
            chart_idx += 1;
        }
    }
}

fn add_field_lists(rpc_params: &mut BTreeMap<String, Value>, params: &SearchParams) {
    // Bugzilla XML-RPC requires field lists as arrays; the REST API accepts CSV strings.
    let include_fields = params
        .include_fields
        .as_deref()
        .unwrap_or(BUG_SEARCH_DEFAULT_FIELDS);
    let include_fields = include_fields
        .split(',')
        .map(|field| Value::from(field.trim()))
        .collect();
    rpc_params.insert("include_fields".into(), Value::Array(include_fields));

    if let Some(exclude_fields) = params.exclude_fields.as_deref() {
        let exclude_fields = exclude_fields
            .split(',')
            .map(|field| Value::from(field.trim()))
            .collect();
        rpc_params.insert("exclude_fields".into(), Value::Array(exclude_fields));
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
