mod discovery;
mod file_identity;
mod model;
mod store;

pub(crate) use discovery::{Discovery, LegacyRefresh};
pub(crate) use store::{ConfigChange, ConfigValidation};

pub use model::{
    Config, CredentialSource, CredentialSourceKind, KeyringAccount, KeyringRef, ServerConfig,
    AUTH_METHOD_SOURCE_DETECTED, AUTH_METHOD_SOURCE_PINNED,
};

#[cfg(all(test, unix))]
use store::fsync_parent_dir;
#[cfg(test)]
pub(crate) fn set_fail_after_temp(on: bool) {
    store::set_fail_after_temp(on);
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
