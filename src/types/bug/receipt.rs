//! Evidence returned by a single Bug.update, independent of any later tagging.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{BzrError, BUGZILLA_INTERNAL_ERROR};

#[derive(Debug, Serialize)]
pub(crate) struct UpdateRecord {
    id: u64,
    outcome: UpdateOutcome,
    receipt: Option<UpdateReceipt>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "lowercase")]
enum UpdateOutcome {
    Confirmed,
    Failed,
    Unknown,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct UpdateReceipt {
    pub last_change_time: String,
    changes: BTreeMap<String, ChangePair>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ChangePair {
    added: String,
    removed: String,
}

impl UpdateRecord {
    pub(crate) fn confirmed(id: u64, receipt: Option<UpdateReceipt>) -> Self {
        Self {
            id,
            outcome: UpdateOutcome::Confirmed,
            receipt,
        }
    }

    pub(crate) fn unknown(id: u64) -> Self {
        Self {
            id,
            outcome: UpdateOutcome::Unknown,
            receipt: None,
        }
    }

    pub(crate) fn is_failed(&self) -> bool {
        matches!(self.outcome, UpdateOutcome::Failed)
    }

    pub(crate) fn is_confirmed(&self) -> bool {
        matches!(self.outcome, UpdateOutcome::Confirmed)
    }

    pub(crate) fn unconfirmed(id: u64, error: &BzrError) -> Self {
        if matches!(
            error,
            BzrError::BugUpdate {
                redirected: true,
                ..
            }
        ) {
            return Self::unknown(id);
        }
        // A server error can follow the commit (e.g. when sending bugmail).
        // HTTP evidence takes precedence over an API-shaped body.
        let refused = match (error.http_status(), error.api_code()) {
            (_, Some(BUGZILLA_INTERNAL_ERROR)) | (Some(408 | 429 | 500..=599), _) => false,
            (Some(400..=499), _) | (None, Some(_)) => true,
            _ => false,
        };
        if !refused {
            return Self::unknown(id);
        }
        Self {
            id,
            outcome: UpdateOutcome::Failed,
            receipt: None,
        }
    }
}
