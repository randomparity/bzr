use serde::Serialize;

use crate::error::BzrError;

/// Classification evidence for one attempted batch operation, not replay permission.
#[derive(Debug, Serialize)]
pub(crate) struct BatchErrorDetails {
    error_type: &'static str,
    exit_code: i32,
}

impl From<&BzrError> for BatchErrorDetails {
    fn from(error: &BzrError) -> Self {
        Self {
            error_type: error.error_type(),
            exit_code: error.exit_code(),
        }
    }
}
