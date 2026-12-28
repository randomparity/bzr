use std::time::Duration;

use serde::Deserialize;

use crate::client::response::ErrorPreview;
use crate::client::BugzillaClient;
use crate::error::{BzrError, Result, BUGZILLA_INTERNAL_ERROR};
use crate::http::XMLRPC_FALLBACK_TIMEOUT;
use crate::server_url::encode_path;
use crate::types::bug::{
    force_id_fields, Bug, BugLinksNode, CreateBugParams, DuplicateCandidate, HistoryEntry,
    NormalizedBugSearch, SearchParams, UpdateBugParams, UpdateRecord, LINKS_ID_CHUNK,
    LINKS_INCLUDE_FIELDS,
};
use crate::types::deserialization::JsonObject;
use crate::types::query::Observation;
use crate::types::transport::ApiMode;

const BUG_VIEW_DEFAULT_FIELDS: &str =
    "id,summary,status,resolution,dupe_of,product,component,version,\
    assigned_to,qa_contact,priority,severity,creation_time,last_change_time,creator,\
    url,whiteboard,keywords,alias,see_also,blocks,depends_on,cc,op_sys,platform,deadline,\
    target_milestone,groups,estimated_time,remaining_time,flags";

#[derive(Deserialize)]
struct BugLinksResponse {
    bugs: Vec<BugLinksNode>,
}

#[derive(Deserialize)]
struct BugListResponse {
    bugs: Vec<Bug>,
}

/// Re-surface the error that forced the search fallback, recording that the
/// fallback itself came back empty. The code is preserved so the Hybrid arm's
/// `Api { code: 100500 }` match still routes on to XML-RPC — it is control
/// flow two frames up, not just display text.
///
/// Only `Api` reaches the caller today (the sole call site matches on
/// `Api { code: BUGZILLA_INTERNAL_ERROR }`); the other arm keeps the function
/// total so a future caller cannot silently lose its error.
fn annotate_search_fallback(mut original: BzrError, id: &str) -> BzrError {
    if let BzrError::Api { message, .. } = original.underlying_mut() {
        message.push_str(" (direct lookup failed; the search fallback returned no row for bug ");
        message.push_str(id);
        message.push_str(" accessible to this account)");
    }
    original
}

#[derive(Deserialize)]
struct HistoryResponse {
    bugs: Vec<HistoryBugEntry>,
}

#[derive(Deserialize)]
struct HistoryBugEntry {
    #[serde(default)]
    id: Option<u64>,
    history: Vec<HistoryEntry>,
}

/// Serialize a normalized search as REST `GET /rest/bug` query pairs.
///
/// Multi-value filters repeat their key; charts are numbered from 1 in the
/// normalized canonical order; URL-imported raw parameters go last, verbatim.
fn rest_search_query(search: &NormalizedBugSearch<'_>) -> Vec<(String, String)> {
    let mut query: Vec<(String, String)> = Vec::new();
    for filter in &search.positive {
        for value in &filter.values {
            query.push((filter.key.to_owned(), (*value).to_owned()));
        }
    }
    for (term, n) in search.charts.iter().zip(1u32..) {
        query.push((format!("f{n}"), term.field.to_owned()));
        query.push((format!("o{n}"), term.operator.to_owned()));
        query.push((format!("v{n}"), term.value.to_owned()));
    }
    let optional = [
        ("quicksearch", search.quicksearch),
        ("include_fields", Some(search.include_fields.as_str())),
        ("exclude_fields", search.exclude_fields.as_deref()),
        ("order", search.order),
    ];
    let strings = search.scalar_filters.iter().copied().chain(
        optional
            .into_iter()
            .filter_map(|(key, value)| value.map(|value| (key, value))),
    );
    query.extend(strings.map(|(key, value)| (key.to_owned(), value.to_owned())));
    let numbers = [
        ("limit", search.limit.map(u64::from)),
        ("offset", search.offset.map(u64::from)),
        ("sharer_id", search.sharer_id),
    ];
    for (key, value) in numbers {
        if let Some(value) = value {
            query.push((key.to_owned(), value.to_string()));
        }
    }
    query.extend(
        search
            .ids
            .iter()
            .map(|id| ("id".to_owned(), id.to_string())),
    );
    query.extend(search.raw_params.iter().cloned());
    query
}

pub(crate) struct BugSearch<'a> {
    client: &'a BugzillaClient,
    mode: ApiMode,
    warning: Option<&'static str>,
}

impl BugzillaClient {
    pub async fn add_external_bug(
        &self,
        mutation: crate::types::bug::ExternalBugMutation<'_>,
    ) -> Result<()> {
        self.xmlrpc_client().add_external_bug(mutation).await
    }

    pub async fn update_external_bug(
        &self,
        mutation: crate::types::bug::ExternalBugMutation<'_>,
    ) -> Result<()> {
        self.xmlrpc_client().update_external_bug(mutation).await
    }

    pub async fn remove_external_bug(
        &self,
        mutation: crate::types::bug::ExternalBugMutation<'_>,
    ) -> Result<()> {
        self.xmlrpc_client().remove_external_bug(mutation).await
    }

    /// Strict, single-attempt read for ADR 0281. None means XML-RPC has no history reader.
    pub(crate) async fn departure_history(
        &self,
        id: u64,
        since: &str,
    ) -> Result<Option<Vec<HistoryEntry>>> {
        if self.api_mode == ApiMode::XmlRpc {
            return Ok(None);
        }
        let request = self
            .strict_http
            .get(self.url(&format!("bug/{id}/history")))
            .query(&[("new_since", since)]);
        let response = self.send_strict_once(request).await?;
        if !response.status().is_success() {
            return Err(BzrError::HttpStatus {
                status: response.status().as_u16(),
                body: String::new(),
            });
        }
        let body = crate::http::read_body_bytes_within(
            response,
            "departure history",
            crate::http::MAX_RESPONSE_BODY_BYTES,
        )
        .await?;
        parse_departure_history(&body, id, since).map(Some)
    }

    /// Collision evidence requires unambiguous attribution and the original server error.
    pub(crate) async fn collision_history(
        &self,
        id: u64,
        since: &str,
    ) -> Result<Vec<HistoryEntry>> {
        if self.api_mode == ApiMode::XmlRpc {
            return Err(BzrError::DataIntegrity(
                "field history requires REST".into(),
            ));
        }
        let value = self
            .collision_json(&format!("bug/{id}/history"), since)
            .await?;
        for bug in Self::collision_rows(&value, "bugs")? {
            for event in Self::collision_rows(bug, "history")? {
                Self::collision_rows(event, "changes")?;
            }
        }
        let data = HistoryResponse::deserialize(value)
            .map_err(|_| BzrError::Deserialize("invalid collision history".into()))?;
        let Ok([row]) = <[_; 1]>::try_from(data.bugs) else {
            return Err(BzrError::DataIntegrity("expected one history row".into()));
        };
        if row.id != Some(id) {
            return Err(BzrError::DataIntegrity(
                "missing or mismatched history ID".into(),
            ));
        }
        Ok(row.history)
    }

    pub async fn get_bug_history_since(
        &self,
        bug_id: u64,
        since: Option<&str>,
    ) -> Result<Vec<HistoryEntry>> {
        let data: HistoryResponse = if let Some(since) = since {
            self.get_json_query(&format!("bug/{bug_id}/history"), &[("new_since", since)])
                .await?
        } else {
            self.get_json(&format!("bug/{bug_id}/history")).await?
        };
        // Callers label these changes with the requested ID, so another bug's row
        // must not pass as this one's (ADR 0255).
        let Some(row) = data.bugs.into_iter().next() else {
            return Err(BzrError::NotFound {
                resource: "bug",
                id: bug_id.to_string(),
            });
        };
        match row.id {
            Some(id) if id != bug_id => Err(BzrError::DataIntegrity(format!(
                "server returned history for bug {id} when bug {bug_id} was requested"
            ))),
            _ => Ok(row.history),
        }
    }

    pub(crate) fn begin_bug_search(&self, params: &SearchParams) -> BugSearch<'_> {
        let raw = params
            .raw_params
            .iter()
            .any(|(key, _)| key != "quicksearch");
        let quicksearch = params.has_quicksearch();
        let force_rest = (raw || quicksearch) && self.api_mode != ApiMode::Rest;
        let warning = if raw && self.api_mode != ApiMode::Rest {
            Some("query contains raw URL parameters that require REST API")
        } else if quicksearch && self.api_mode == ApiMode::XmlRpc && self.api_mode_explicit {
            Some("quicksearch requires REST API")
        } else {
            None
        };
        BugSearch {
            client: self,
            mode: if force_rest {
                ApiMode::Rest
            } else {
                self.api_mode
            },
            warning,
        }
    }

    pub async fn search_bugs(&self, params: &SearchParams) -> Result<Vec<Bug>> {
        let mut search = self.begin_bug_search(params);
        search.execute(params).await
    }

    /// Hybrid-mode search: try REST, fall back to XML-RPC only when the REST
    /// result is empty AND structured filters are present.
    ///
    /// The retry exists to paper over Bugzilla extensions whose REST handlers
    /// misbehave for structured filters but whose XML-RPC handlers do not.
    /// Quicksearch must stay on REST: XML-RPC can ignore the predicate and
    /// return unrelated bugs (issue #1105, ADR 0132). A summary-only search also
    /// treats an empty REST result as authoritative (issue #152).
    ///
    /// The XML-RPC retry is capped at `fallback_timeout`; on cap-out the empty
    /// REST result is returned and a warning is logged. The cap is
    /// parameterized so tests can supply a short value without slowing the
    /// suite. Production callers pass [`XMLRPC_FALLBACK_TIMEOUT`].
    pub(crate) async fn search_bugs_hybrid(
        &self,
        search: &NormalizedBugSearch<'_>,
        fallback_timeout: Duration,
    ) -> Result<Vec<Bug>> {
        let rest_bugs = self.search_bugs_rest(search).await?;
        if !rest_bugs.is_empty() || search.has_quicksearch() || !search.has_structured_filters() {
            return Ok(rest_bugs);
        }
        tracing::info!(
            "REST search returned empty with active structured filters, \
             retrying via XML-RPC"
        );
        let xmlrpc = self.xmlrpc_client();
        if let Ok(result) = tokio::time::timeout(fallback_timeout, xmlrpc.search_bugs(search)).await
        {
            result
        } else {
            tracing::warn!(
                "XML-RPC search fallback timed out after {}s — returning the \
                 empty REST result. To skip future fallbacks for this server, \
                 pass --api rest or set api_mode = \"rest\" in config.",
                fallback_timeout.as_secs()
            );
            Ok(rest_bugs)
        }
    }
}

impl BugSearch<'_> {
    fn warn_once(&mut self) {
        if let Some(reason) = self.warning.take() {
            tracing::warn!(
                "{reason}; ignoring configured {} mode",
                self.client.api_mode
            );
        }
    }

    pub(crate) async fn execute(&mut self, params: &SearchParams) -> Result<Vec<Bug>> {
        let search = NormalizedBugSearch::new(params)?;
        tracing::debug!(?params, %self.client.api_mode, "search parameters");
        self.warn_once();
        match self.mode {
            ApiMode::Rest => self.client.search_bugs_rest(&search).await,
            ApiMode::XmlRpc => self.client.xmlrpc_client().search_bugs(&search).await,
            ApiMode::Hybrid => {
                self.client
                    .search_bugs_hybrid(&search, XMLRPC_FALLBACK_TIMEOUT)
                    .await
            }
        }
    }

    /// A Hybrid scan can switch source only before accepting its first page.
    /// A later empty page on that same source proves the scan has ended.
    pub(crate) async fn complete_page(&mut self, params: &SearchParams) -> Result<Vec<Bug>> {
        let search = NormalizedBugSearch::new(params)?;
        self.warn_once();
        if self.mode == ApiMode::XmlRpc {
            return self
                .client
                .xmlrpc_client()
                .complete_search_page(&search)
                .await;
        }
        let response = self.client.request_search_page(&search).await?;
        let bugs = BugzillaClient::complete_search_response(response).await?;
        if self.mode == ApiMode::Hybrid && bugs.is_empty() && search.has_structured_filters() {
            self.mode = ApiMode::XmlRpc;
            let fallback = self.client.xmlrpc_client().complete_search_page(&search);
            return tokio::time::timeout(XMLRPC_FALLBACK_TIMEOUT, fallback)
                .await
                .map_err(|_| {
                    BzrError::XmlRpc("Bug.search fallback timed out. Retry with --api rest.".into())
                })?;
        }
        self.mode = ApiMode::Rest;
        Ok(bugs)
    }
}

impl BugzillaClient {
    async fn search_bugs_rest(&self, search: &NormalizedBugSearch<'_>) -> Result<Vec<Bug>> {
        let resp = self.request_search_page(search).await?;
        let data: BugListResponse = self.parse_json(resp).await?;
        Ok(data.bugs)
    }

    async fn request_search_page(
        &self,
        search: &NormalizedBugSearch<'_>,
    ) -> Result<reqwest::Response> {
        let req = self.apply_auth(
            self.http
                .get(self.url("bug"))
                .query(&rest_search_query(search)),
        );
        let label = search.has_quicksearch().then_some("REST bug quicksearch");
        if search.raw_params.is_empty() {
            self.send_read_with_diagnostic_label(req, label).await
        } else {
            self.send_with_diagnostic_label(req, label).await
        }
    }

    /// Fetch a single bug by numeric ID or alias string.
    ///
    /// Unlike `get_bug_history_since`, `get_comments_since`, and `get_attachments`,
    /// this method accepts `&str` because Bugzilla supports alias lookup here.
    /// The returned `Bug.id` (u64) can be passed to those numeric-only methods.
    ///
    /// In Hybrid mode, the retry chain is: REST direct → REST search (on 100500)
    /// → XML-RPC. The first two steps happen inside `get_bug_rest`; the XML-RPC
    /// fallback here catches transport failures and residual 100500 errors.
    pub async fn get_bug(
        &self,
        id: &str,
        include_fields: Option<&str>,
        exclude_fields: Option<&str>,
    ) -> Result<Bug> {
        // Guarantee `id` is fetched so the non-defaulted `Bug.id` deserializes.
        let (inc, exc) = force_id_fields(include_fields, exclude_fields);
        let (include_fields, exclude_fields) = (inc.as_deref(), exc.as_deref());
        match self.api_mode {
            ApiMode::XmlRpc => {
                self.xmlrpc_client()
                    .get_bug(id, include_fields, exclude_fields)
                    .await
            }
            ApiMode::Hybrid => {
                let rest_result = self.get_bug_rest(id, include_fields, exclude_fields).await;
                match &rest_result {
                    Err(e) if self.permits_transport_fallback(e) => {
                        tracing::info!("REST bug lookup failed, retrying via XML-RPC");
                        self.xmlrpc_client()
                            .get_bug(id, include_fields, exclude_fields)
                            .await
                    }
                    Err(error) if error.api_code() == Some(BUGZILLA_INTERNAL_ERROR) => {
                        // get_bug_rest() already retries 100500 via the search
                        // endpoint; this arm catches the case where the search
                        // endpoint also fails with 100500.
                        tracing::info!(
                            "REST bug lookup returned 100500, \
                             retrying via XML-RPC"
                        );
                        self.xmlrpc_client()
                            .get_bug(id, include_fields, exclude_fields)
                            .await
                    }
                    _ => rest_result,
                }
            }
            ApiMode::Rest => self.get_bug_rest(id, include_fields, exclude_fields).await,
        }
    }

    async fn send_bug_lookup(
        &self,
        request: reqwest::RequestBuilder,
        id: &str,
    ) -> Result<reqwest::Response> {
        if id.is_empty() {
            return self.send(request).await;
        }
        let label = (!id.bytes().all(|b| b.is_ascii_digit())).then_some("REST bug lookup");
        self.send_read_with_diagnostic_label(request, label).await
    }

    async fn get_bug_rest(
        &self,
        id: &str,
        include_fields: Option<&str>,
        exclude_fields: Option<&str>,
    ) -> Result<Bug> {
        if matches!(id, "." | "..") {
            return Err(BzrError::input_field(
                format!("Cannot look up alias '{id}' via REST. Use the numeric bug ID."),
                "id",
                Some(id.to_owned()),
            ));
        }
        let fields = include_fields.unwrap_or(BUG_VIEW_DEFAULT_FIELDS);
        let mut req_builder = self
            .http
            .get(self.url(&format!("bug/{}", encode_path(id))))
            .query(&[("include_fields", fields)]);
        if let Some(fields) = exclude_fields {
            req_builder = req_builder.query(&[("exclude_fields", fields)]);
        }
        let req = self.apply_auth(req_builder);
        let result: Result<BugListResponse> = match self.send_bug_lookup(req, id).await {
            Ok(resp) => self.parse_json(resp).await,
            Err(error) => Err(error),
        };

        // If the direct endpoint fails with a server internal error (100500),
        // retry via the search endpoint (/rest/bug?id=X). Some Bugzilla
        // extensions only hook into the direct lookup path and crash there.
        // The original error travels with the retry: the search path filters
        // rows the caller cannot see into an empty result rather than
        // faulting, so an empty retry must not be reported as "not found".
        let data = match result {
            Err(original) if original.api_code() == Some(BUGZILLA_INTERNAL_ERROR) => {
                tracing::debug!("direct bug lookup returned 100500, retrying via search endpoint");
                return self
                    .get_bug_via_search(id, fields, exclude_fields, original)
                    .await;
            }
            other => other?,
        };

        data.bugs
            .into_iter()
            .next()
            .ok_or_else(|| BzrError::NotFound {
                resource: "bug",
                id: id.to_string(),
            })
    }

    /// Retry a failed direct lookup through the search endpoint.
    ///
    /// `original` is the error that forced the retry. When the search returns
    /// no row it is re-surfaced instead of `NotFound`: Bugzilla's search path
    /// omits bugs the caller cannot see rather than faulting, so an empty
    /// result here means "the fallback could not answer", not "no such bug"
    /// (issue #504, ADR 0015).
    async fn get_bug_via_search(
        &self,
        id: &str,
        include_fields: &str,
        exclude_fields: Option<&str>,
        original: BzrError,
    ) -> Result<Bug> {
        let mut req_builder = self
            .http
            .get(self.url("bug"))
            .query(&[("id", id), ("include_fields", include_fields)]);
        if let Some(fields) = exclude_fields {
            req_builder = req_builder.query(&[("exclude_fields", fields)]);
        }
        let req = self.apply_auth(req_builder);
        let resp = self.send_bug_lookup(req, id).await?;
        let data: BugListResponse = self.parse_json(resp).await?;
        data.bugs.into_iter().next().ok_or_else(|| {
            tracing::debug!("search fallback returned no accessible row; surfacing original error");
            annotate_search_fallback(original, id)
        })
    }

    /// Fetch the isolated link node for a graph's **root** id.
    ///
    /// Unlike [`Self::get_bug_links_nodes`], this reads Bugzilla's direct
    /// endpoint, which faults on a bug the caller may not see. The search
    /// endpoint that batches the related ids answers an inaccessible id with a
    /// filtered 200 carrying no error at all, so a root read there could not
    /// tell "omitted because invisible" from "omitted because absent" and
    /// reported a permission denial as `NotFound` (issue #719). ADR 0015
    /// reserves `NotFound` for the direct path returning an empty result with
    /// no error payload, which is the one case still mapped to it here.
    ///
    /// This reads the same direct endpoint as [`Self::get_bug`] but does not
    /// call it, and the difference is load-bearing rather than incidental:
    /// `get_bug` yields a [`Bug`], and the only way to a `BugLinksNode` from
    /// there is `BugLinksNode::from_bug`, which can express just the three core
    /// relations and leaves `duplicates`, `regressed_by`, and `regressions`
    /// empty. Those are the BMO relations, and this node seeds the traversal —
    /// so routing through `get_bug` would silently truncate the root's adjacency
    /// on Red Hat and Mozilla deployments. Deserializing `BugLinksResponse`
    /// keeps all six. Do not "simplify" this into a `get_bug` call (ADR 0060).
    ///
    /// That warning is about the **REST** arm only. The `XmlRpc` arm below does
    /// go through `from_bug` and does accept the truncation, because XML-RPC
    /// answers with a `Bug`, which has no field for the three BMO relations in
    /// the first place — there is nothing there to lose. So the two arms can
    /// disagree on a root's BMO adjacency on a deployment that populates those
    /// fields, and that predates this change.
    pub(crate) async fn get_bug_links_root_node(&self, id: u64) -> Result<BugLinksNode> {
        match self.api_mode {
            ApiMode::XmlRpc => self
                .xmlrpc_client()
                .get_bug(&id.to_string(), None, None)
                .await
                .map(|bug| BugLinksNode::from_bug(&bug)),
            ApiMode::Rest | ApiMode::Hybrid => self.get_bug_links_root_node_rest(id).await,
        }
    }

    async fn get_bug_links_root_node_rest(&self, id: u64) -> Result<BugLinksNode> {
        let req_builder = self
            .http
            .get(self.url(&format!("bug/{id}")))
            .query(&[("include_fields", LINKS_INCLUDE_FIELDS)]);
        let req = self.apply_auth(req_builder);
        let result: Result<BugLinksResponse> = match self.send_read(req).await {
            Ok(resp) => self.parse_json(resp).await,
            Err(error) => Err(error),
        };

        // The direct endpoint is the one some Bugzilla extensions hook and
        // crash on with 100500, which is why `get_bug_rest` retries through
        // search. Moving the root read here carries that retry with it, or
        // `bug links` stops working on those deployments while the related-id
        // half of the walk keeps succeeding. The original error travels with
        // the retry: search omits rows the caller cannot see, so an empty
        // retry is "the fallback could not answer", never `NotFound`
        // (issue #504, ADR 0015).
        let data = match result {
            Err(original) if original.api_code() == Some(BUGZILLA_INTERNAL_ERROR) => {
                tracing::debug!(
                    "direct links root lookup returned 100500, retrying via search endpoint"
                );
                return self
                    .get_bug_links_nodes_rest(&[id])
                    .await?
                    .into_iter()
                    .next()
                    .ok_or_else(|| annotate_search_fallback(original, &id.to_string()));
            }
            other => other?,
        };

        data.bugs
            .into_iter()
            .next()
            .ok_or_else(|| BzrError::NotFound {
                resource: "bug",
                id: id.to_string(),
            })
    }

    /// Fetch isolated link nodes for `ids`. Inaccessible/nonexistent ids are
    /// omitted from the result; the caller decides whether an omission is fatal
    /// (root not found) or skippable (a related bug). REST/Hybrid batch the
    /// request in `LINKS_ID_CHUNK`-sized chunks; XML-RPC fetches one id per call.
    pub(crate) async fn get_bug_links_nodes(&self, ids: &[u64]) -> Result<Vec<BugLinksNode>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        match self.api_mode {
            ApiMode::XmlRpc => {
                let mut nodes = Vec::with_capacity(ids.len());
                for &id in ids {
                    match self
                        .xmlrpc_client()
                        .get_bug(&id.to_string(), None, None)
                        .await
                    {
                        Ok(bug) => nodes.push(BugLinksNode::from_bug(&bug)),
                        Err(BzrError::NotFound { .. }) => {}
                        Err(e) => return Err(e),
                    }
                }
                Ok(nodes)
            }
            ApiMode::Rest | ApiMode::Hybrid => self.get_bug_links_nodes_rest(ids).await,
        }
    }

    async fn get_bug_links_nodes_rest(&self, ids: &[u64]) -> Result<Vec<BugLinksNode>> {
        let mut nodes = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(LINKS_ID_CHUNK) {
            let mut req_builder = self.http.get(self.url("bug"));
            for &id in chunk {
                req_builder = req_builder.query(&[("id", id)]);
            }
            req_builder = req_builder.query(&[("include_fields", LINKS_INCLUDE_FIELDS)]);
            let req = self.apply_auth(req_builder);
            let resp = self.send_read(req).await?;
            let data: BugLinksResponse = self.parse_json(resp).await?;
            nodes.extend(data.bugs);
        }
        Ok(nodes)
    }

    /// Create a new bug. Always uses REST (XML-RPC mutation support is not implemented).
    pub async fn create_bug(&self, params: &CreateBugParams) -> Result<u64> {
        self.post_json_id("bug", params).await
    }

    /// Update a bug. Always uses REST (XML-RPC mutation support is not implemented).
    pub async fn update_bug(&self, id: u64, updates: &UpdateBugParams) -> Result<()> {
        self.put_json(&format!("bug/{id}"), updates).await
    }

    /// Preserve write evidence for CLI updates. Attachment comment privacy only
    /// needs the ordinary mutation check in `update_bug`.
    pub(crate) async fn update_bug_with_receipt(
        &self,
        id: u64,
        updates: &UpdateBugParams,
    ) -> Result<UpdateRecord> {
        let path = format!("bug/{id}");
        let (response, redirected) = crate::tls::observe_redirects(async || {
            self.send_json_put(&path, updates, ErrorPreview::BugUpdate)
                .await
        })
        .await;
        let result = match response {
            Ok(resp) => Self::parse_bug_update(resp, id).await,
            Err(error) => Err(error),
        };
        match result {
            Ok(_) if redirected => Ok(UpdateRecord::unknown(id)),
            Ok(record) => Ok(record),
            Err(source) => Err(BzrError::BugUpdate {
                id,
                redirected,
                source: Box::new(source),
            }),
        }
    }

    /// Both duplicate reads use XML-RPC, including on REST-configured servers.
    pub(crate) async fn duplicate_summary(&self, id: u64) -> Result<String> {
        self.xmlrpc_client().duplicate_summary(id).await
    }

    pub(crate) async fn possible_duplicates(
        &self,
        summary: &str,
        product: Option<&str>,
    ) -> Result<Vec<DuplicateCandidate>> {
        self.xmlrpc_client()
            .possible_duplicates(summary, product)
            .await
    }

    /// Refuse out-of-range XML-RPC bug IDs before connecting.
    pub(crate) fn validate_xmlrpc_bug_id(id: u64) -> Result<()> {
        crate::xmlrpc::xmlrpc_id(id, "bug ID").map(drop)
    }

    /// Update personal bug tags through XML-RPC. Bugzilla exposes this operation
    /// only as `Bug.update_tags`; it deliberately does not fall back to REST.
    pub async fn update_bug_tags(&self, id: u64, add: &[String], remove: &[String]) -> Result<()> {
        self.xmlrpc_client().update_bug_tags(id, add, remove).await
    }
}

fn parse_departure_history(body: &[u8], id: u64, since: &str) -> Result<Vec<HistoryEntry>> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Envelope {
        bugs: [JsonObject<Row>; 1],
    }

    #[derive(Deserialize)]
    struct Row {
        id: u64,
        history: Vec<JsonObject<Entry>>,
    }

    #[derive(Deserialize)]
    struct Entry {
        who: String,
        when: String,
        changes: Vec<JsonObject<crate::types::bug::FieldChange>>,
    }

    let invalid = || BzrError::DataIntegrity(format!("Invalid history for bug {id}"));
    // The byte deserializer can skip UTF-8 validation for ignored fields such as aliases.
    let body = std::str::from_utf8(body).map_err(|_| invalid())?;
    let JsonObject(envelope): JsonObject<Envelope> =
        serde_json::from_str(body).map_err(|_| invalid())?;
    let [JsonObject(row)] = envelope.bugs;
    if row.id != id {
        return Err(invalid());
    }
    let mut recorded = Vec::new();
    for JsonObject(entry) in row.history {
        if !Observation::valid_time(&entry.when)
            || entry.who.is_empty()
            || entry.changes.is_empty()
            || entry
                .changes
                .iter()
                .any(|change| change.0.field_name.is_empty())
        {
            return Err(invalid());
        }
        if entry.when.as_str() > since {
            recorded.push(HistoryEntry {
                when: entry.when,
                who: entry.who,
                changes: entry.changes.into_iter().map(|change| change.0).collect(),
            });
        }
    }
    Ok(recorded)
}

#[cfg(test)]
#[path = "bug_tests.rs"]
mod tests;
