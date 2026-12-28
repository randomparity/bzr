//! Strict projections for flag requests. Ordinary views may omit the flags entirely.

use serde::de::{Error as _, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::client::BugzillaClient;
use crate::error::{BzrError, Result};
use crate::types::deserialization::{option_bool_from_int_or_bool, JsonObject};
use crate::types::flag::{RequestAttachment, RequestBug};
use crate::types::user::WhoamiResponse;
use crate::types::ApiMode;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoginProof {
    #[serde(default, deserialize_with = "option_bool_from_int_or_bool")]
    result: Option<bool>,
    #[serde(default, rename = "faults")]
    _no_faults: [serde::de::IgnoredAny; 0],
}

fn valid_login(name: &str) -> bool {
    !name.is_empty() && name.trim() == name
}

#[derive(Deserialize)]
struct Identity {
    #[serde(flatten)]
    user: WhoamiResponse,
    #[serde(default, rename = "faults")]
    _no_faults: [serde::de::IgnoredAny; 0],
}

#[derive(Deserialize)]
struct Response<T> {
    bugs: T,
    #[serde(default, rename = "faults")]
    _no_faults: [serde::de::IgnoredAny; 0],
}

// A map collection would silently overwrite a repeated key for the requested bug.
struct AttachmentList(String, Vec<JsonObject<RequestAttachment>>);

impl<'de> Deserialize<'de> for AttachmentList {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct OneBug;

        impl<'de> Visitor<'de> for OneBug {
            type Value = AttachmentList;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("one bug's attachment list")
            }

            fn visit_map<M: MapAccess<'de>>(
                self,
                mut map: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                let (id, rows) = map
                    .next_entry()?
                    .ok_or_else(|| M::Error::custom("missing bug"))?;
                if map.next_key::<serde::de::IgnoredAny>()?.is_some() {
                    return Err(M::Error::custom("extra bug"));
                }
                Ok(AttachmentList(id, rows))
            }
        }

        d.deserialize_map(OneBug)
    }
}

impl BugzillaClient {
    pub(crate) fn warn_if_requests_override_mode(&self) {
        if self.api_mode == ApiMode::XmlRpc {
            tracing::warn!("bug requests requires REST, ignoring XML-RPC mode");
        }
    }

    pub(crate) async fn request_login(&self) -> Result<String> {
        let request = self.strict_http.get(self.url("whoami"));
        let Identity { user, .. } = match self.request_evidence(request, "whoami").await {
            Ok(user) => user,
            Err(error)
                if matches!(
                    error.underlying(),
                    BzrError::Api { code: 32614, .. } | BzrError::HttpStatus { status: 404, .. }
                ) =>
            {
                // 5.0 and 5.2 have no native whoami. A user search alone proves nothing.
                return self.confirm_request_login().await;
            }
            Err(error) => return Err(error),
        };
        let conflicting = user
            .name
            .as_ref()
            .zip(user.login.as_ref())
            .is_some_and(|(name, login)| !name.eq_ignore_ascii_case(login));
        user.name
            .or(user.login)
            .filter(|name| user.id > 0 && !conflicting && valid_login(name))
            .ok_or_else(|| {
                BzrError::Auth("whoami did not confirm a single authenticated login".into())
            })
    }

    // Keep current-method proof on the same strict HTTP and fault policy as the scan.
    async fn confirm_request_login(&self) -> Result<String> {
        let email = self
            .email_hint
            .as_deref()
            .filter(|name| valid_login(name))
            .ok_or_else(|| {
                BzrError::Auth("configure a valid email to confirm the current login".into())
            })?;
        let request = self
            .strict_http
            .get(self.url("valid_login"))
            .query(&[("login", email)]);
        let proof: LoginProof = self.request_evidence(request, "valid_login").await?;
        if proof.result != Some(true) {
            return Err(BzrError::Auth(
                "valid_login did not confirm the configured credentials".into(),
            ));
        }
        Ok(email.to_owned())
    }

    pub(crate) async fn request_page(
        &self,
        field: &str,
        login: &str,
        offset: u32,
    ) -> Result<Vec<RequestBug>> {
        // Bugzilla's equals can be case sensitive. The command checks the full login.
        let request = self.strict_http.get(self.url("bug")).query(&[
            ("f1", field),
            ("o1", "substring"),
            ("v1", login),
            ("order", "bug_id"),
            ("include_fields", "id,flags"),
            ("limit", "100"),
            ("offset", &offset.to_string()),
        ]);
        let response: Response<Vec<JsonObject<RequestBug>>> =
            self.request_evidence(request, "Bug.search").await?;
        let rows = response.bugs;
        if rows.len() > 100 {
            return Err(BzrError::DataIntegrity(
                "Bug.search exceeded the 100-bug page limit".into(),
            ));
        }
        Ok(rows.into_iter().map(|row| row.0).collect())
    }

    pub(crate) async fn attachment_flags(&self, bug_id: u64) -> Result<Vec<RequestAttachment>> {
        let request = self
            .strict_http
            .get(self.url(&format!("bug/{bug_id}/attachment")))
            .query(&[("include_fields", "id,bug_id,flags")]);
        let response: Response<AttachmentList> =
            self.request_evidence(request, "Bug.attachments").await?;
        let AttachmentList(id, rows) = response.bugs;
        if id != bug_id.to_string()
            || rows
                .iter()
                .any(|JsonObject(a)| a.bug_id != bug_id || a.id == 0)
        {
            return Err(BzrError::DataIntegrity(format!(
                "invalid attachment identities for bug {bug_id}"
            )));
        }
        Ok(rows.into_iter().map(|row| row.0).collect())
    }
}
