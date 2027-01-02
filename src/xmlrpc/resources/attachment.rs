use std::collections::BTreeMap;

use crate::error::{BzrError, Result};
use crate::types::attachment::Attachment;
use crate::xmlrpc::protocol::Value;
use crate::xmlrpc::protocol::XmlRpcClient;
use crate::xmlrpc::resources::mappers::{
    get_datetime_str, get_flags, get_nonempty_str, get_optional_bool_flag, get_str, get_u64,
    lookup_bug_entry, require_u64, xmlrpc_id, EXPECTED_STRUCT_RESPONSE,
};

const ATTACHMENT_LIST_FIELDS: &[&str] = &[
    "id",
    "bug_id",
    "file_name",
    "summary",
    "content_type",
    "creator",
    "creation_time",
    "last_change_time",
    "size",
    "is_obsolete",
    "is_private",
    "is_patch",
    "flags",
];

impl XmlRpcClient {
    #[cfg(any(test, feature = "test-helpers"))]
    pub async fn get_attachments(&self, bug_id: u64) -> Result<Vec<Attachment>> {
        Ok(self.find_attachments(bug_id).await?.unwrap_or_default())
    }

    /// `None` when the answer has no entry for the bug, unlike a bug that has
    /// no attachments.
    pub(crate) async fn find_attachments(&self, bug_id: u64) -> Result<Option<Vec<Attachment>>> {
        let mut rpc_params = BTreeMap::new();
        let bug_id_value = xmlrpc_id(bug_id, "bug ID")?;
        rpc_params.insert("ids".into(), Value::Array(vec![bug_id_value]));
        let include_fields = ATTACHMENT_LIST_FIELDS
            .iter()
            .copied()
            .map(Value::from)
            .collect();
        rpc_params.insert("include_fields".into(), Value::Array(include_fields));

        let result = self.call("Bug.attachments", rpc_params).await?;
        extract_attachments(&result, bug_id)
    }

    pub(crate) async fn get_attachment_metadata(&self, attachment_id: u64) -> Result<Attachment> {
        let mut rpc_params = BTreeMap::new();
        rpc_params.insert(
            "exclude_fields".into(),
            Value::Array(vec![Value::from("data")]),
        );
        let id_value = xmlrpc_id(attachment_id, "attachment ID")?;
        rpc_params.insert("attachment_ids".into(), Value::Array(vec![id_value]));

        let result = self.call("Bug.attachments", rpc_params).await?;
        extract_attachment_by_id(&result, attachment_id)
    }
    pub(crate) async fn download_attachment(
        &self,
        attachment_id: u64,
    ) -> Result<(Attachment, std::io::Take<std::fs::File>)> {
        use crate::client::attachment_stream::{extract, Protocol};
        let params = BTreeMap::from([(
            "attachment_ids".into(),
            Value::Array(vec![xmlrpc_id(attachment_id, "attachment ID")?]),
        )]);
        let response = self.send_call("Bug.attachments", params, false).await?;
        let extracted = extract(response, Protocol::Xml).await?;
        let value = crate::xmlrpc::protocol::parsing::parse_response(&extracted.body)?;
        let attachment = extract_attachment_by_id(&value, attachment_id)?;
        if attachment.id != attachment_id {
            return Err(BzrError::DataIntegrity(
                "attachment XML key and embedded ID disagree".into(),
            ));
        }
        let stream = extracted.select(attachment.data.as_deref(), attachment_id)?;
        Ok((attachment, stream))
    }
}

fn extract_attachments(response: &Value, bug_id: u64) -> Result<Option<Vec<Attachment>>> {
    let Some(bug_entry) = lookup_bug_entry(response, bug_id)? else {
        return Ok(None);
    };

    let attachments_arr = bug_entry
        .as_array()
        .ok_or_else(|| BzrError::XmlRpc("expected attachments array".into()))?;

    let mut attachments = Vec::with_capacity(attachments_arr.len());
    for a in attachments_arr {
        attachments.push(value_to_attachment(a)?);
    }
    Ok(Some(attachments))
}

fn extract_attachment_by_id(response: &Value, attachment_id: u64) -> Result<Attachment> {
    let top = response
        .as_struct()
        .ok_or_else(|| BzrError::XmlRpc(EXPECTED_STRUCT_RESPONSE.into()))?;

    let attachments_struct = top
        .get("attachments")
        .and_then(Value::as_struct)
        .ok_or_else(|| {
            BzrError::XmlRpc("expected attachments to be a struct keyed by attachment ID".into())
        })?;

    let key = attachment_id.to_string();
    let entry = attachments_struct
        .get(&key)
        .ok_or_else(|| BzrError::NotFound {
            resource: "attachment",
            id: attachment_id.to_string(),
        })?;

    let mut attachment = value_to_attachment(entry)?;
    attachment.data = match entry.as_struct().and_then(|fields| fields.get("data")) {
        Some(Value::Base64(bytes)) => Some(base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            bytes,
        )),
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    };
    Ok(attachment)
}

fn value_to_attachment(val: &Value) -> Result<Attachment> {
    let m = val
        .as_struct()
        .ok_or_else(|| BzrError::XmlRpc("expected struct for attachment".into()))?;

    Ok(Attachment {
        id: require_u64(m, "id", "attachment")?,
        bug_id: get_u64(m, "bug_id"),
        file_name: get_str(m, "file_name"),
        summary: get_str(m, "summary"),
        content_type: get_str(m, "content_type"),
        creator: get_nonempty_str(m, "creator"),
        creation_time: get_datetime_str(m, "creation_time"),
        last_change_time: get_datetime_str(m, "last_change_time"),
        size: get_u64(m, "size"),
        is_obsolete: get_optional_bool_flag(m, "is_obsolete"),
        is_private: get_optional_bool_flag(m, "is_private"),
        is_patch: get_optional_bool_flag(m, "is_patch"),
        flags: get_flags(m, "flags"),
        data: None,
    })
}

#[cfg(test)]
#[path = "attachment_tests.rs"]
mod tests;
