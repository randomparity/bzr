//! Visible activity since a refused update's guard token.

use std::fmt;

use serde::Serialize;

use crate::output::escape_terminal_controls as escape;

/// Separate sources because history may be unsupported or omit comment activity.
#[derive(Debug, Serialize)]
pub struct CollisionEvidence {
    pub(crate) fields: Evidence<FieldEdit>,
    pub(crate) comments: Evidence<NewComment>,
}

impl CollisionEvidence {
    #[must_use]
    pub fn unavailable(reason: &str) -> Self {
        Self {
            fields: Evidence::Unavailable {
                reason: reason.into(),
            },
            comments: Evidence::Unavailable {
                reason: reason.into(),
            },
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub(crate) enum Evidence<T> {
    Available { entries: Vec<T> },
    Empty,
    Unavailable { reason: String },
}

#[derive(Debug, Serialize)]
pub(crate) struct FieldEdit {
    pub who: String,
    pub when: String,
    pub field: String,
    pub removed: Option<String>,
    pub added: Option<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct NewComment {
    pub who: String,
    pub when: String,
    pub id: u64,
}

impl fmt::Display for CollisionEvidence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "visible field history: {}; new visible comments: {}",
            self.fields, self.comments
        )
    }
}

impl<T: fmt::Display> fmt::Display for Evidence<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("none recorded"),
            Self::Unavailable { reason } => write!(f, "unavailable ({})", escape(reason)),
            Self::Available { entries } => {
                for (index, entry) in entries.iter().enumerate() {
                    if index > 0 {
                        f.write_str("; ")?;
                    }
                    entry.fmt(f)?;
                }
                Ok(())
            }
        }
    }
}

impl fmt::Display for FieldEdit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value = |s: &Option<String>| {
            s.as_deref()
                .map_or_else(|| "unknown".to_owned(), |v| format!("“{}”", escape(v)))
        };
        write!(
            f,
            "{} {} changed {} from {} to {}",
            self.when,
            escape(&self.who),
            escape(&self.field),
            value(&self.removed),
            value(&self.added)
        )
    }
}

impl fmt::Display for NewComment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} posted comment #{}",
            self.when,
            escape(&self.who),
            self.id
        )
    }
}
