use std::collections::BTreeMap;

use crate::error::{BzrError, Result};
use crate::types::comment::Comment;
use crate::xmlrpc::protocol::Value;
use crate::xmlrpc::protocol::XmlRpcClient;
use crate::xmlrpc::resources::mappers::{
    get_datetime_str, get_nonempty_str, get_optional_bool_flag, get_str, get_str_array, get_u64,
    lookup_bug_entry, require_u64, xmlrpc_id,
};

impl XmlRpcClient {
    pub async fn get_comments_since(
        &self,
        bug_id: u64,
        since: Option<&str>,
    ) -> Result<Vec<Comment>> {
        let result = self
            .call("Bug.comments", Self::comment_params(bug_id, since)?)
            .await?;
        extract_comments(&result, bug_id)
    }

    fn comment_params(bug_id: u64, since: Option<&str>) -> Result<BTreeMap<String, Value>> {
        let mut rpc_params = BTreeMap::new();
        let bug_id_value = xmlrpc_id(bug_id, "bug ID")?;
        rpc_params.insert("ids".into(), Value::Array(vec![bug_id_value]));
        if let Some(s) = since {
            rpc_params.insert("new_since".into(), Value::from(s));
        }

        Ok(rpc_params)
    }

    #[cfg(test)]
    pub(crate) async fn collision_comments(&self, id: u64, since: &str) -> Result<Vec<Comment>> {
        let params = Self::comment_params(id, Some(since))?;
        let response = self.send_call("Bug.comments", params, false).await?;
        if response.status() == reqwest::StatusCode::PARTIAL_CONTENT {
            return Err(BzrError::Deserialize("partial collision response".into())
                .with_http_response(response.status().as_u16(), None, None));
        }
        if !response.status().is_success() {
            return Err(BzrError::HttpStatus {
                status: response.status().as_u16(),
                body: String::new(),
            });
        }
        // Only Bug.comments accepts bare empty arrays in a complete read.
        Self::read_complete_response::<true>(response, "Bug.comments", "Bug.comments")
            .await
            .and_then(|result| collision_rows(&result, id))
            .map_err(|error| match error {
                BzrError::XmlRpc(_) => {
                    BzrError::Deserialize("malformed Bug.comments response".into())
                }
                other => other,
            })
    }
}

fn comment_array(response: &Value, bug_id: u64) -> Result<&[Value]> {
    // No entry for this bug is the server saying it has no record of it, not
    // that the bug has zero comments — Bugzilla returns the key with an empty
    // array for that. Conflating them drops the bug silently, which is
    // invisible once the caller requests several (issue #699).
    let Some(bug_entry) = lookup_bug_entry(response, bug_id)? else {
        return Err(BzrError::NotFound {
            resource: "bug",
            id: bug_id.to_string(),
        });
    };

    let entry_struct = bug_entry
        .as_struct()
        .ok_or_else(|| BzrError::XmlRpc("expected bug entry struct".into()))?;

    entry_struct
        .get("comments")
        .ok_or_else(|| BzrError::Deserialize("Bug.comments missing comments array".into()))?
        .as_array()
        .ok_or_else(|| BzrError::XmlRpc("expected comments array".into()))
}

fn extract_comments(response: &Value, bug_id: u64) -> Result<Vec<Comment>> {
    comment_array(response, bug_id)?
        .iter()
        .map(value_to_comment)
        .collect()
}

#[cfg(test)]
fn collision_rows(response: &Value, id: u64) -> Result<Vec<Comment>> {
    if response
        .as_struct()
        .and_then(|top| top.get("comments"))
        .is_some_and(|other| other.as_struct().is_none())
    {
        return Err(BzrError::Deserialize(
            "ambiguous Bug.comments response".into(),
        ));
    }
    let rows = comment_array(response, id)?;
    let mut comments = Vec::with_capacity(rows.len());
    for row in rows {
        let comment = value_to_comment(row)?;
        if row.as_struct().is_some_and(|m| m.contains_key("bug_id")) && comment.bug_id != Some(id) {
            return Err(BzrError::Deserialize("invalid Bug.comments parent".into()));
        }
        comments.push(comment);
    }
    Ok(comments)
}

fn value_to_comment(val: &Value) -> Result<Comment> {
    let m = val
        .as_struct()
        .ok_or_else(|| BzrError::XmlRpc("expected struct for comment".into()))?;

    Ok(Comment {
        id: require_u64(m, "id", "comment")?,
        bug_id: get_u64(m, "bug_id"),
        text: get_str(m, "text"),
        creator: get_nonempty_str(m, "creator"),
        creation_time: get_datetime_str(m, "creation_time"),
        count: get_u64(m, "count"),
        is_private: get_optional_bool_flag(m, "is_private"),
        attachment_id: get_u64(m, "attachment_id"),
        tags: get_str_array(m, "tags"),
    })
}

#[cfg(test)]
#[path = "comment_tests.rs"]
mod tests;
