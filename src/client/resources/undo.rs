//! REST proof reads. Keep missing and empty values distinct.

use crate::client::BugzillaClient;
use crate::error::{BzrError, Result};
use crate::types::ApiMode;
use serde_json::Value;

const PROJECTION: &str = concat!(
    "id,last_change_time,summary,whiteboard,url,priority,severity,platform,op_sys,",
    "version,target_milestone,assigned_to,qa_contact,cc,keywords,see_also,product"
);

impl BugzillaClient {
    pub(crate) fn for_undo(mut self) -> Result<Self> {
        if self.api_mode_explicit && self.api_mode == ApiMode::XmlRpc {
            return Err(BzrError::input(
                "Bug undo requires a REST server. Select REST mode.".into(),
            ));
        }
        // A redirect could carry a write to a different target, even replaying its body.
        self.http = self.strict_http.clone();
        // Keep the two collision evidence reads on the same REST endpoint in Hybrid too.
        self.api_mode = ApiMode::Rest;
        Ok(self)
    }

    async fn undo_rows(&self, request: reqwest::RequestBuilder, key: &str) -> Result<Vec<Value>> {
        let invalid =
            || BzrError::DataIntegrity(format!("Missing or ambiguous {key} in undo preflight"));
        let mut body = self
            .evidence_json(request, crate::client::response::Evidence::Undo)
            .await?;
        if body
            .get("faults")
            .is_some_and(|v| !v.as_array().is_some_and(Vec::is_empty))
        {
            return Err(invalid());
        }
        let rows = body
            .get_mut(key)
            .and_then(Value::as_array_mut)
            .ok_or_else(invalid)?;
        if !rows.iter().all(Value::is_object) {
            return Err(invalid());
        }
        Ok(std::mem::take(rows))
    }

    pub(crate) async fn undo_bug(&self, id: u64) -> Result<Value> {
        let request = self
            .http
            .get(self.url(&format!("bug/{id}")))
            .query(&[("include_fields", PROJECTION)]);
        let mut rows = self.undo_rows(request, "bugs").await?;
        if let [bug] = rows.as_mut_slice() {
            if bug.get("id").and_then(Value::as_u64) == Some(id) {
                return Ok(bug.take());
            }
        }
        Err(BzrError::DataIntegrity(format!(
            "Expected exactly bug #{id} in undo preflight"
        )))
    }

    pub(crate) async fn undo_product(&self, name: &str) -> Result<Option<Value>> {
        let request = self.http.get(self.url("product")).query(&[
            ("names", name),
            ("include_fields", "name,versions,milestones"),
        ]);
        let mut rows = self.undo_rows(request, "products").await?;
        Ok(exact(&mut rows, name).map(Value::take))
    }

    pub(crate) async fn undo_login(&self, name: &str) -> Result<bool> {
        let request = self
            .http
            .get(self.url("user"))
            .query(&[("names", name), ("include_fields", "id,name,can_login")]);
        let mut rows = self.undo_rows(request, "users").await?;
        Ok(exact(&mut rows, name).is_some_and(|user| {
            user.get("id")
                .and_then(Value::as_u64)
                .is_some_and(|id| id > 0)
                && user.get("can_login") == Some(&Value::Bool(true))
        }))
    }

    pub(crate) async fn undo_keywords(&self) -> Result<Option<Value>> {
        let request = self.http.get(self.url("field/bug/keywords"));
        let mut rows = self.undo_rows(request, "fields").await?;
        Ok(exact(&mut rows, "keywords").map(Value::take))
    }
}

fn exact<'a>(rows: &'a mut [Value], name: &str) -> Option<&'a mut Value> {
    match rows {
        [row] if row.get("name").and_then(Value::as_str) == Some(name) => Some(row),
        _ => None,
    }
}
