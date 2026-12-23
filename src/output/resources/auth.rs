//! Credential-free presentation of successful authentication mutations.

use serde::Serialize;

use crate::output::result_types::{ActionKind, ResourceKind};

/// Authentication status without the credential used or returned by the server.
#[derive(Debug, Serialize)]
pub(crate) struct AuthResult<'a> {
    server: &'a str,
    resource: ResourceKind,
    action: ActionKind,
}

impl<'a> AuthResult<'a> {
    pub(crate) fn logged_in(server: &'a str) -> Self {
        Self {
            server,
            resource: ResourceKind::Auth,
            action: ActionKind::LoggedIn,
        }
    }

    pub(crate) fn logged_out(server: &'a str) -> Self {
        Self {
            server,
            resource: ResourceKind::Auth,
            action: ActionKind::LoggedOut,
        }
    }
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod tests;
