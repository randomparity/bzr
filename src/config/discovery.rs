use std::path::PathBuf;

use serde::{de::DeserializeOwned, ser::SerializeMap, Deserialize, Serialize};

use crate::types::transport::{ApiMode, AuthMethod};

use super::model::{
    KeyringRef, ServerConfig, AUTH_METHOD_SOURCE_DETECTED, AUTH_METHOD_SOURCE_PINNED,
};

const GENERATION: i64 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum LegacyRefresh {
    AnonymousMode,
    ApiKeySettings,
}

#[derive(Debug, Clone, Default, Serialize)]
pub(crate) struct Discovery {
    url: String,
    generation: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) api_mode: Option<ApiMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) server_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) auth_method: Option<AuthMethod>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) auth_method_source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) server_extensions: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) server_extensions_known: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) bug_field_names: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) legacy_refresh: Vec<LegacyRefresh>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) legacy_auth_method: Option<AuthMethod>,
    #[serde(skip)]
    legacy_auth_source: Option<String>,
    #[serde(skip)]
    pub(crate) imported_legacy: bool,
}

fn normalized_endpoint(url: &str) -> &str {
    url.trim_end_matches('/')
}

impl Discovery {
    fn new(url: &str) -> Self {
        Self {
            url: normalized_endpoint(url).to_owned(),
            generation: GENERATION,
            ..Self::default()
        }
    }

    fn decode(url: &str, value: toml::Value) -> Option<Self> {
        let mut fields = value.try_into::<toml::Table>().ok()?;
        let stored_url = fields.get("url")?.as_str()?;
        if normalized_endpoint(stored_url) != normalized_endpoint(url)
            || fields.get("generation")?.as_integer()? != GENERATION
        {
            return None;
        }
        let mut result = Self::new(url);
        result.api_mode = observation(&mut fields, "api_mode");
        result.server_version = observation(&mut fields, "server_version");
        if result.version().is_none() {
            result.api_mode = None;
            result.server_version = None;
        }
        result.auth_method = observation(&mut fields, "auth_method");
        result.auth_method_source = observation(&mut fields, "auth_method_source");
        result.server_extensions = observation(&mut fields, "server_extensions");
        result.server_extensions_known = observation(&mut fields, "server_extensions_known");
        result.bug_field_names = observation(&mut fields, "bug_field_names");
        result.legacy_refresh = observation(&mut fields, "legacy_refresh").unwrap_or_default();
        result.legacy_auth_method = observation(&mut fields, "legacy_auth_method");
        Some(result)
    }

    pub(crate) fn version(&self) -> Option<(ApiMode, &str)> {
        self.api_mode.zip(self.server_version.as_deref())
    }

    pub(crate) fn previous_auth_for_diagnostic(&self) -> Option<AuthMethod> {
        self.legacy_auth_method.or(self.auth_method)
    }

    pub(crate) fn confirmed_auth(&self) -> Option<AuthMethod> {
        self.auth_method
            .filter(|_| self.auth_method_source.as_deref() == Some(AUTH_METHOD_SOURCE_DETECTED))
    }

    fn has_data(&self) -> bool {
        self.version().is_some()
            || self.auth_method.is_some()
            || self.server_extensions.is_some()
            || self.bug_field_names.is_some()
            || !self.legacy_refresh.is_empty()
            || self.legacy_auth_method.is_some()
    }
}

fn observation<T: DeserializeOwned>(fields: &mut toml::Table, key: &str) -> Option<T> {
    fields.remove(key)?.try_into().ok()
}

impl ServerConfig {
    pub(crate) fn matches_endpoint(&self, endpoint: &str) -> bool {
        normalized_endpoint(&self.url) == normalized_endpoint(endpoint)
    }

    pub(crate) fn discovery_for(&self, endpoint: &str) -> Option<&Discovery> {
        let discovery = self.discovery.as_ref()?;
        let endpoint = normalized_endpoint(endpoint);
        (self.matches_endpoint(endpoint)
            && discovery.url == endpoint
            && discovery.generation == GENERATION)
            .then_some(discovery)
    }

    pub(crate) fn discovery_mut(&mut self, endpoint: &str) -> Option<&mut Discovery> {
        if !self.matches_endpoint(endpoint) {
            return None;
        }
        if self.discovery_for(endpoint).is_none() {
            self.discovery = Some(Discovery::new(endpoint));
        }
        self.discovery.as_mut()
    }

    pub(crate) fn pinned_auth_method(&self) -> Option<AuthMethod> {
        self.auth_method
            .filter(|_| self.auth_method_source.as_deref() == Some(AUTH_METHOD_SOURCE_PINNED))
    }

    pub(crate) fn reusable_auth_method(&self) -> Option<AuthMethod> {
        self.pinned_auth_method()
            .or_else(|| self.discovery_for(&self.url)?.confirmed_auth())
    }

    pub(crate) fn discovered_mode(&self) -> Option<ApiMode> {
        self.discovery_for(&self.url)?
            .version()
            .map(|(mode, _)| mode)
    }

    pub(crate) fn displayed_auth(&self) -> (Option<AuthMethod>, Option<&str>) {
        if let Some(method) = self.pinned_auth_method() {
            return (Some(method), Some(AUTH_METHOD_SOURCE_PINNED));
        }
        let Some(discovery) = self.discovery_for(&self.url) else {
            return (None, None);
        };
        if discovery.imported_legacy {
            (
                discovery.legacy_auth_method,
                discovery.legacy_auth_source.as_deref(),
            )
        } else {
            (
                discovery.auth_method,
                discovery
                    .confirmed_auth()
                    .map(|_| AUTH_METHOD_SOURCE_DETECTED),
            )
        }
    }
}

#[derive(Deserialize)]
struct ProfileInput {
    url: String,
    api_key: Option<String>,
    api_key_env: Option<String>,
    api_key_command: Option<Vec<String>>,
    api_key_keyring: Option<KeyringRef>,
    token: Option<String>,
    email: Option<String>,
    auth_method: Option<toml::Value>,
    #[serde(default, deserialize_with = "legacy_observation")]
    auth_method_source: Option<String>,
    api_mode: Option<ApiMode>,
    server_version: Option<toml::Value>,
    #[serde(default, deserialize_with = "legacy_observation")]
    server_extensions: Option<Vec<String>>,
    #[serde(default, deserialize_with = "legacy_observation")]
    server_extensions_url: Option<String>,
    #[serde(default, deserialize_with = "legacy_observation")]
    server_extensions_known: Option<Vec<String>>,
    #[serde(default, deserialize_with = "legacy_observation")]
    bug_field_names: Option<Vec<String>>,
    #[serde(default, deserialize_with = "legacy_observation")]
    bug_field_names_url: Option<String>,
    #[serde(default)]
    tls_insecure: bool,
    #[serde(default)]
    tls_insecure_acknowledged: bool,
    tls_ca_cert: Option<PathBuf>,
    tls_pin_sha256: Option<String>,
    tls_pin_issuer: Option<String>,
    tls_pin_issuer_der: Option<String>,
    discovery: Option<toml::Value>,
}

fn legacy_observation<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: DeserializeOwned,
{
    Ok(toml::Value::deserialize(deserializer)?.try_into().ok())
}

impl ProfileInput {
    fn into_profile(mut self, method: Option<AuthMethod>, pinned: bool) -> ServerConfig {
        let auth_method = method.filter(|_| pinned);
        let api_mode = self.api_mode.filter(|mode| match &self.server_version {
            None => true,
            Some(version) => version
                .as_str()
                .is_some_and(|version| !legacy_mode_matches(*mode, version)),
        });
        let discovery = match self.discovery.take() {
            Some(value) => Discovery::decode(&self.url, value),
            None => Some(self.import_observations(method, auth_method, api_mode)),
        };
        ServerConfig {
            url: self.url,
            api_key: self.api_key,
            api_key_env: self.api_key_env,
            api_key_command: self.api_key_command,
            api_key_keyring: self.api_key_keyring,
            token: self.token,
            email: self.email,
            auth_method,
            auth_method_source: auth_method.map(|_| AUTH_METHOD_SOURCE_PINNED.to_owned()),
            api_mode,
            discovery: discovery.filter(Discovery::has_data),
            tls_insecure: self.tls_insecure,
            tls_insecure_acknowledged: self.tls_insecure_acknowledged,
            tls_ca_cert: self.tls_ca_cert,
            tls_pin_sha256: self.tls_pin_sha256,
            tls_pin_issuer: self.tls_pin_issuer,
            tls_pin_issuer_der: self.tls_pin_issuer_der,
        }
    }

    fn import_observations(
        &mut self,
        method: Option<AuthMethod>,
        pin: Option<AuthMethod>,
        explicit_mode: Option<ApiMode>,
    ) -> Discovery {
        let url = normalized_endpoint(&self.url);
        let mut discovery = Discovery::new(url);
        discovery.imported_legacy = true;
        let matching = |stored: Option<&str>| stored.map(normalized_endpoint) == Some(url);
        if matching(self.server_extensions_url.as_deref()) {
            discovery.server_extensions = self.server_extensions.take();
            discovery.server_extensions_known = self.server_extensions_known.take();
        }
        if matching(self.bug_field_names_url.as_deref()) {
            discovery.bug_field_names = self.bug_field_names.take();
        }
        if pin.is_none() {
            discovery.legacy_auth_method = method;
            discovery.legacy_auth_source = self.auth_method_source.take();
        }
        let valid_legacy_mode =
            self.api_mode.is_some() && self.server_version.as_ref().is_none_or(toml::Value::is_str);
        let lost_mode = valid_legacy_mode && explicit_mode.is_none();
        if lost_mode {
            discovery.legacy_refresh.push(LegacyRefresh::AnonymousMode);
        }
        let auth_refresh = pin.is_none()
            && method.is_some()
            && (valid_legacy_mode
                || discovery.legacy_auth_source.as_deref() != Some(AUTH_METHOD_SOURCE_DETECTED));
        if auth_refresh || pin.is_some() && lost_mode {
            discovery.legacy_refresh.push(LegacyRefresh::ApiKeySettings);
        }
        discovery
    }
}

/// Match either version mapping used by a writer of the flat layout.
fn legacy_mode_matches(mode: ApiMode, version: &str) -> bool {
    let mut parts = version.split('.');
    let major = parts.next().and_then(|part| part.parse::<u32>().ok());
    let minor_text = parts.next();
    let minor = minor_text.and_then(|part| part.parse::<u32>().ok());
    let before_plus_suffix = match (major, minor) {
        (Some(0..=4), _) => ApiMode::XmlRpc,
        (Some(5), Some(1..)) | (Some(6..), _) => ApiMode::Rest,
        _ => ApiMode::Hybrid,
    };
    let also_rest = major == Some(5)
        && parts.next().is_none()
        && minor_text
            .and_then(|part| part.strip_suffix('+'))
            .and_then(|part| part.parse::<u32>().ok())
            .is_some_and(|minor| minor >= 1);
    mode == before_plus_suffix || mode == ApiMode::Rest && also_rest
}

impl<'de> Deserialize<'de> for ServerConfig {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut input = ProfileInput::deserialize(deserializer)?;
        let pinned = input.auth_method_source.as_deref() == Some(AUTH_METHOD_SOURCE_PINNED);
        let method = match input.auth_method.take() {
            Some(value) if pinned => Some(value.try_into().map_err(|_| {
                serde::de::Error::custom("invalid pinned auth_method; use header or query_param")
            })?),
            Some(value) => value.try_into().ok(),
            None => None,
        };
        Ok(input.into_profile(method, pinned))
    }
}

fn optional<S: SerializeMap, T: Serialize + ?Sized>(
    map: &mut S,
    key: &str,
    value: Option<&T>,
) -> Result<(), S::Error> {
    if let Some(value) = value {
        map.serialize_entry(key, value)?;
    }
    Ok(())
}

impl Serialize for ServerConfig {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("url", &self.url)?;
        optional(&mut map, "api_key", self.api_key.as_deref())?;
        optional(&mut map, "api_key_env", self.api_key_env.as_deref())?;
        optional(&mut map, "api_key_command", self.api_key_command.as_deref())?;
        optional(&mut map, "api_key_keyring", self.api_key_keyring.as_ref())?;
        optional(&mut map, "token", self.token.as_deref())?;
        optional(&mut map, "email", self.email.as_deref())?;
        if let Some(pinned) = self.pinned_auth_method() {
            map.serialize_entry("auth_method", &pinned)?;
            map.serialize_entry("auth_method_source", AUTH_METHOD_SOURCE_PINNED)?;
        }
        optional(&mut map, "api_mode", self.api_mode.as_ref())?;
        optional(&mut map, "tls_insecure", self.tls_insecure.then_some(&true))?;
        optional(
            &mut map,
            "tls_insecure_acknowledged",
            self.tls_insecure_acknowledged.then_some(&true),
        )?;
        optional(&mut map, "tls_ca_cert", self.tls_ca_cert.as_deref())?;
        optional(&mut map, "tls_pin_sha256", self.tls_pin_sha256.as_deref())?;
        optional(&mut map, "tls_pin_issuer", self.tls_pin_issuer.as_deref())?;
        optional(
            &mut map,
            "tls_pin_issuer_der",
            self.tls_pin_issuer_der.as_deref(),
        )?;
        optional(
            &mut map,
            "discovery",
            self.discovery_for(&self.url)
                .filter(|cache| cache.has_data()),
        )?;
        map.end()
    }
}
