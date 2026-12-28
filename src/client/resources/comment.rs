use serde::Deserialize;

use crate::client::BugzillaClient;
use crate::error::Result;
use crate::server_url::encode_rest_identifier;
use crate::types::comment::{AddCommentParams, Comment, UpdateCommentTagsParams};

#[derive(Deserialize)]
struct CommentBugEntry {
    comments: Vec<Comment>,
}

/// Flat envelope variant: `{"comments": [...]}` at the root. Observed
/// on some Bugzilla 5.0.x deployments (issue #135).
#[derive(Deserialize)]
struct FlatCommentsResponse {
    comments: Vec<Comment>,
}

fn extract_flat_comment_envelope(value: &serde_json::Value) -> Result<Vec<Comment>> {
    let resp = FlatCommentsResponse::deserialize(value)
        .map_err(|e| crate::error::BzrError::Deserialize(format!("comments flat envelope: {e}")))?;
    Ok(resp.comments)
}

impl BugzillaClient {
    /// In Hybrid mode, comments are fetched via XML-RPC `Bug.comments`
    /// rather than REST. Private comments come back over either
    /// protocol whenever the server honoured the credential; what
    /// varies is whether it did. Bugzilla 5.0 and 5.2 ignore the
    /// `X-BUGZILLA-API-KEY` header on REST and answer anonymously with
    /// `200` and the private comments removed — indistinguishable from
    /// a thread that has none (issues #125, #714). XML-RPC carries the
    /// key in the request body, so it is unaffected by which auth
    /// method the REST endpoint accepts. REST is the fallback when the
    /// server doesn't expose `xmlrpc.cgi`. ADR-0059 records the
    /// per-version measurement.
    pub async fn get_comments_since(
        &self,
        bug_id: u64,
        since: Option<&str>,
    ) -> Result<Vec<Comment>> {
        let mut comments = self
            .dispatch_xmlrpc_first(
                &format!("comment list (bug {bug_id})"),
                || self.get_comments_since_rest(bug_id, since),
                || async { self.xmlrpc_client().get_comments_since(bug_id, since).await },
            )
            .await?;
        // The flat `{"comments": [...]}` envelope carries no bug context, and
        // XML-RPC may omit the field, so a record can arrive unattributed. A
        // server-supplied value wins; the keyed lookup above is what rules out
        // another bug's records reaching this point mislabelled.
        for comment in &mut comments {
            comment.bug_id.get_or_insert(bug_id);
        }
        Ok(comments)
    }

    pub(crate) async fn collision_comments(&self, id: u64, since: &str) -> Result<Vec<Comment>> {
        self.dispatch_xmlrpc_first(
            "collision comments",
            || async {
                let value = self
                    .collision_json(&format!("bug/{id}/comment"), since)
                    .await?;
                let entry = value
                    .get("bugs")
                    .and_then(|bugs| bugs.get(id.to_string()))
                    .unwrap_or(&value);
                for row in Self::collision_rows(entry, "comments")? {
                    // Option<u64> would conflate a supplied null with an omitted parent.
                    if row
                        .get("bug_id")
                        .is_some_and(|parent| parent.as_u64() != Some(id))
                    {
                        return Err(crate::error::BzrError::Deserialize(
                            "invalid collision comment parent".into(),
                        ));
                    }
                }
                Self::extract_comments_for(&value, id)
            },
            || self.xmlrpc_client().collision_comments(id, since),
        )
        .await
    }

    async fn get_comments_since_rest(
        &self,
        bug_id: u64,
        since: Option<&str>,
    ) -> Result<Vec<Comment>> {
        let path_str = format!("bug/{bug_id}/comment");
        let value = if let Some(since) = since {
            // get_json_query returns typed T; we need the raw Value for try_envelopes.
            // Build the request manually.
            let req = self.apply_auth(
                self.http
                    .get(self.url(&path_str))
                    .query(&[("new_since", since)]),
            );
            let resp = self.send_read(req).await?;
            self.parse_json_value(resp).await?
        } else {
            self.get_json_value(&path_str).await?
        };
        Self::extract_comments_for(&value, bug_id)
    }

    /// Pull one bug's comments out of a REST response.
    ///
    /// The `bugs` map is keyed by bug ID, and the requested key is the only
    /// correct entry: taking whichever key happened to come first would label
    /// another bug's comments as this one's, which the flat multi-ID array has
    /// no way to detect. ADR-0024 sets the same ID-equality rule for
    /// `bug adjacency`.
    fn extract_comments_for(value: &serde_json::Value, bug_id: u64) -> Result<Vec<Comment>> {
        let Some(bugs) = value.get("bugs") else {
            // No `bugs` key at all: the flat `{"comments": [...]}` envelope is
            // the only shape left, and its error is the right diagnosis when it
            // does not match (issue #135).
            return Self::try_envelopes(value, &[("comments", extract_flat_comment_envelope)]);
        };
        let Some(bugs) = bugs.as_object() else {
            // Present but not a map. That is a broken envelope, and reporting it
            // as a missing bug would tell the operator the bug does not exist.
            return Err(crate::error::BzrError::Deserialize(
                "comments `bugs` envelope: expected an object keyed by bug ID".into(),
            ));
        };
        if let Some(entry) = bugs.get(&bug_id.to_string()) {
            return CommentBugEntry::deserialize(entry)
                .map(|e| e.comments)
                .map_err(|e| {
                    crate::error::BzrError::Deserialize(format!("comments `bugs` envelope: {e}"))
                });
        }
        // The map answered without this bug. Only an *empty* map means the
        // server keyed nothing at all, which is where a flat `comments` array
        // may still carry the thread. A map keyed for other bugs is a specific
        // answer about different bugs, and those records must never be
        // relabelled as this one's by the caller's backfill.
        if bugs.is_empty() {
            if let Ok(comments) =
                Self::try_envelopes(value, &[("comments", extract_flat_comment_envelope)])
            {
                return Ok(comments);
            }
        }
        // The server answered and has no record of this bug: a per-resource
        // failure the multi-ID loop can skip under `--permissive`.
        Err(crate::error::BzrError::NotFound {
            resource: "bug",
            id: bug_id.to_string(),
        })
    }

    pub async fn update_comment_tags(
        &self,
        comment_id: u64,
        params: &UpdateCommentTagsParams,
    ) -> Result<Vec<String>> {
        self.put_json_response(&format!("bug/comment/{comment_id}/tags"), params)
            .await
    }

    pub async fn search_comment_tags(&self, query: &str) -> Result<Vec<String>> {
        if query.is_empty() {
            // Empty searches have no selector for alternate-route dispatch.
            let request = self.apply_auth(self.http.get(self.url("bug/comment/tags/")));
            let response = self.send(request).await?;
            return self.parse_json(response).await;
        }
        let segment = encode_rest_identifier(query, "comment tag")?;
        self.get_json(&format!("bug/comment/tags/{segment}")).await
    }

    pub async fn add_comment(&self, bug_id: u64, params: &AddCommentParams) -> Result<u64> {
        self.post_json_id(&format!("bug/{bug_id}/comment"), params)
            .await
    }
}

#[cfg(test)]
impl BugzillaClient {
    /// Test-only thin wrapper around the private REST path so tests can
    /// exercise envelope tolerance without going through API-mode dispatch.
    pub(crate) async fn get_comments_since_rest_for_test(
        &self,
        bug_id: u64,
        since: Option<&str>,
    ) -> Result<Vec<Comment>> {
        self.get_comments_since_rest(bug_id, since).await
    }
}

#[cfg(test)]
#[path = "comment_tests.rs"]
mod tests;
