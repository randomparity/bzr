use serde::{Deserialize, Serialize};

/// Represents the four valid flag status values in Bugzilla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagStatus {
    /// `+` — flag granted
    Grant,
    /// `-` — flag denied
    Deny,
    /// `?` — flag requested
    Request,
    /// `X` — flag cleared/removed
    Clear,
}

impl FlagStatus {
    pub fn to_char(self) -> char {
        match self {
            FlagStatus::Grant => '+',
            FlagStatus::Deny => '-',
            FlagStatus::Request => '?',
            FlagStatus::Clear => 'X',
        }
    }
}

impl std::fmt::Display for FlagStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_char())
    }
}

impl Serialize for FlagStatus {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_char(self.to_char())
    }
}

impl<'de> Deserialize<'de> for FlagStatus {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        match s.as_str() {
            "+" => Ok(FlagStatus::Grant),
            "-" => Ok(FlagStatus::Deny),
            "?" => Ok(FlagStatus::Request),
            "X" => Ok(FlagStatus::Clear),
            other => Err(serde::de::Error::custom(format!(
                "invalid flag status: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FlagUpdate {
    pub name: String,
    pub status: FlagStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requestee: Option<String>,
}

/// A flag as returned on a bug or attachment view response.
///
/// Distinct from the write-side [`FlagUpdate`]: `status` is the raw server
/// token (`"+"`, `"-"`, `"?"`) kept as an optional string so an unexpected value
/// cannot make a view fail to deserialize. `name` and `status` are optional so
/// omitted response fields serialize as `null` instead of becoming empty strings,
/// and `setter` (who set the flag) is surfaced when present.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Flag {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requestee: Option<String>,
}

impl Flag {
    /// Concise one-line rendering for table/detail output, symmetric with the
    /// `name?(user@example.com)` flag-input syntax: `name` + status token, with
    /// the requestee in parentheses when present (e.g. `review?`, `review+`,
    /// `review?(bob@example.com)`).
    pub fn render_inline(&self) -> String {
        let name = self
            .name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or("<missing-name>");
        let status = self
            .status
            .as_deref()
            .filter(|status| !status.is_empty())
            .unwrap_or("<missing-status>");
        match &self.requestee {
            Some(requestee) => format!("{name}{status}({requestee})"),
            None => format!("{name}{status}"),
        }
    }
}

#[cfg(test)]
#[path = "flag_tests.rs"]
mod tests;

/// The queue needs evidence that tolerant bug and attachment views may omit.
#[derive(Deserialize)]
pub(crate) struct RequestBug {
    pub id: u64,
    pub flags: Vec<super::deserialization::JsonObject<RequestFlag>>,
}

#[derive(Deserialize)]
pub(crate) struct RequestAttachment {
    pub id: u64,
    pub bug_id: u64,
    pub flags: Vec<super::deserialization::JsonObject<RequestFlag>>,
}

#[derive(Deserialize, PartialEq, Eq)]
pub(crate) struct RequestFlag {
    pub id: u64,
    pub name: String,
    pub status: FlagStatus,
    pub setter: String,
    #[serde(default, deserialize_with = "present_login")]
    pub requestee: Option<String>,
    pub modification_date: String,
}

// An untargeted request omits requestee. A present null cannot establish that.
fn present_login<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}

#[derive(Serialize)]
pub(crate) struct FlagRequest {
    pub flag: String,
    pub direction: &'static str,
    pub other_party: Option<String>,
    pub bug_id: u64,
    pub attachment_id: Option<u64>,
    pub modification_date: String,
}
