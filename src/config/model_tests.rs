#![expect(clippy::expect_used)]

use std::fmt::Write as _;

use super::*;

#[test]
fn from_url_with_env_key_preserves_email() {
    let cfg = ServerConfig::from_url_with_env_key(
        "https://bugs.example.com".to_string(),
        "BUGZILLA_API_KEY".to_string(),
        Some("alice@example.com".to_string()),
    );
    assert_eq!(cfg.email.as_deref(), Some("alice@example.com"));
}

#[test]
fn from_url_with_env_key_none_email_is_none() {
    let cfg = ServerConfig::from_url_with_env_key(
        "https://bugs.example.com".to_string(),
        "BUGZILLA_API_KEY".to_string(),
        None,
    );
    assert!(cfg.email.is_none());
}

// ── auth_method provenance stamp (ADR-0066) ───────────────────────

#[test]
fn auth_method_is_trusted_only_for_known_markers() {
    let stamped = |source: Option<&str>| ServerConfig {
        url: "https://bugs.example.com".to_string(),
        auth_method: Some(AuthMethod::Header),
        auth_method_source: source.map(str::to_owned),
        ..ServerConfig::default()
    };

    // An unstamped value predates the stamp and may predate the differential
    // probe, so it must not be trusted.
    assert!(!stamped(None).auth_method_is_trusted());
    // A marker written by a newer bzr means nothing to this build.
    assert!(!stamped(Some("something-else")).auth_method_is_trusted());
    // An empty stamp is not a marker either.
    assert!(!stamped(Some("")).auth_method_is_trusted());

    assert!(!stamped(Some(AUTH_METHOD_SOURCE_DETECTED)).auth_method_is_trusted());
    assert!(stamped(Some(AUTH_METHOD_SOURCE_PINNED)).auth_method_is_trusted());
}

#[test]
fn unknown_auth_method_source_deserializes_instead_of_failing_the_load() {
    // The whole point of `Option<String>` over an enum: a marker written by a
    // future bzr must not make the config file unreadable to every command.
    let config: Config = toml::from_str(
        r#"
default_server = "test"

[servers.test]
url = "https://bugs.example.com"
auth_method = "header"
auth_method_source = "from-the-future"
"#,
    )
    .expect("an unrecognised auth_method_source must still deserialize");

    let srv = &config.servers["test"];
    assert_eq!(srv.auth_method_source, None);
    assert_eq!(srv.displayed_auth().1, Some("from-the-future"));
    assert!(
        !srv.auth_method_is_trusted(),
        "an unknown marker is a cache miss, not a trusted value"
    );
}

#[test]
fn absent_auth_method_source_round_trips_without_emitting_the_key() {
    let config: Config = toml::from_str(
        r#"
default_server = "test"

[servers.test]
url = "https://bugs.example.com"
auth_method = "header"
"#,
    )
    .expect("a config predating the stamp must load");
    assert_eq!(config.servers["test"].auth_method_source, None);

    let rendered = toml::to_string(&config).expect("config must serialize");
    assert!(
        !rendered.contains("auth_method_source"),
        "an unset stamp must not be written back into user config files"
    );
}

#[test]
fn from_url_with_env_key_preserves_url_and_env_var() {
    let cfg = ServerConfig::from_url_with_env_key(
        "https://bugs.example.com".to_string(),
        "MY_API_KEY_VAR".to_string(),
        Some("user@example.com".to_string()),
    );
    assert_eq!(cfg.url, "https://bugs.example.com");
    assert_eq!(cfg.api_key_env.as_deref(), Some("MY_API_KEY_VAR"));
}

#[test]
fn tls_insecure_acknowledgment_model_contract() {
    for value in [
        "",
        "tls_insecure_acknowledged = false",
        "tls_insecure_acknowledged = true",
    ] {
        let source = format!("url = \"https://example.com\"\ntls_insecure = true\n{value}");
        let server: ServerConfig = toml::from_str(&source).expect("valid server");
        let serialized = toml::to_string(&server).expect("serialize server");
        assert_eq!(
            serialized.contains("tls_insecure_acknowledged = true"),
            value.ends_with("true")
        );
        server.validate_tls("test").expect("valid TLS settings");
    }
    let invalid: ServerConfig =
        toml::from_str("url = \"https://example.com\"\ntls_insecure_acknowledged = true")
            .expect("valid boolean type");
    assert!(invalid.validate_tls("test").is_err());
    assert!(toml::from_str::<ServerConfig>(
        "url = \"https://example.com\"\ntls_insecure_acknowledged = \"true\""
    )
    .is_err());
}

#[test]
fn credential_command_counts_as_a_source_and_validates_argv() {
    let config: super::ServerConfig = toml::from_str(
        r#"url = "https://example.test"
api_key = "fixture"
api_key_command = ["fixture-helper", "read"]"#,
    )
    .expect("valid test TOML");
    assert!(config.validate("sample").is_err());
    for argv in ["[]", r#"[""]"#, r#"["   "]"#, r#"["./relative"]"#] {
        let server: super::ServerConfig = toml::from_str(&format!(
            "url = 'https://example.test'\napi_key_command = {argv}"
        ))
        .expect("valid test TOML");
        assert!(server.validate("sample").is_err(), "{argv}");
    }
}

#[test]
fn config_discovery_legacy_mode_matrix() {
    for (mode, version, expected) in [
        ("rest", None, Some(ApiMode::Rest)),
        ("rest", Some("5.0.6"), Some(ApiMode::Rest)),
        ("hybrid", Some("5.0.6"), None),
        ("hybrid", Some("5.3+"), None),
        ("rest", Some("5.3+"), None),
        ("xmlrpc", Some("5.3+"), Some(ApiMode::XmlRpc)),
        ("xmlrpc", Some("4.4"), None),
    ] {
        let mut fixture = format!("url = 'https://example.test'\napi_mode = '{mode}'\n");
        if let Some(version) = version {
            writeln!(fixture, "server_version = '{version}'").expect("write to string");
        }
        let profile: ServerConfig = toml::from_str(&fixture).expect("legacy profile decodes");
        assert_eq!(
            profile.api_mode, expected,
            "{mode} with version {version:?}"
        );
    }
}

#[test]
fn config_discovery_canonical_save() {
    let profile: ServerConfig = toml::from_str(
        "url = 'https://example.test/'\napi_mode = 'hybrid'\nserver_version = '5.0.6'\n\
         auth_method = 'header'\nauth_method_source = 'differential-probe'\n",
    )
    .expect("legacy profile decodes");
    let serialized = toml::to_string_pretty(&profile).expect("canonical profile encodes");
    let canonical: toml::Table = toml::from_str(&serialized).expect("valid table");
    assert!(canonical.get("server_version").is_none());
    assert!(canonical.get("auth_method").is_none());
    assert_eq!(
        canonical["discovery"]["legacy_auth_method"].as_str(),
        Some("header")
    );
    assert_eq!(
        canonical["discovery"]["url"].as_str(),
        Some("https://example.test")
    );
    let reloaded: ServerConfig = toml::from_str(&serialized).expect("canonical profile decodes");
    assert_eq!(
        toml::to_string_pretty(&reloaded).expect("canonical profile re-encodes"),
        serialized
    );
}

#[test]
fn config_discovery_unknown_or_stale() {
    for (endpoint, generation, method, trusted) in [
        ("https://example.test", 1, "header", true),
        ("https://example.test", 1, "unknown", false),
        ("https://example.test", 9, "unknown", false),
        ("https://other.test", 1, "header", false),
    ] {
        let fixture = format!(
            "url = 'https://example.test/'\napi_mode = 'rest'\n[discovery]\nurl = '{endpoint}'\n\
             generation = {generation}\nauth_method = '{method}'\n\
             auth_method_source = 'differential-probe'\n"
        );
        let profile: ServerConfig =
            toml::from_str(&fixture).expect("profile policy stays readable");
        assert_eq!(profile.api_mode, Some(ApiMode::Rest));
        assert_eq!(profile.auth_method_is_trusted(), trusted);
    }
}

#[test]
fn discovery_review_ignores_malformed_superseded_flat_observations() {
    let fixture = "url = 'https://example.test'\nserver_extensions = false\n\
        api_mode = 'xmlrpc'\nserver_version = 5\n\
        auth_method = 'retired-method'\nauth_method_source = 5\nbug_field_names = 5\n[discovery]\n\
        url = 'https://example.test'\ngeneration = 1\napi_mode = 'rest'\nserver_version = '5.2'";
    let profile: ServerConfig =
        toml::from_str(fixture).expect("canonical discovery supersedes flat cache");
    assert_eq!(profile.discovered_mode(), Some(ApiMode::Rest));
    assert_eq!(
        profile.api_mode,
        Some(ApiMode::XmlRpc),
        "explicit override is preserved"
    );
    let saved = toml::to_string(&profile).expect("profile serializes");
    let table: toml::Table = toml::from_str(&saved).expect("read canonical output");
    assert_eq!(table["api_mode"].as_str(), Some("xmlrpc"));
    assert!(table.get("server_version").is_none());
    assert!(!profile.auth_method_is_trusted());
    assert!(toml::from_str::<ServerConfig>(
        "url = 'https://example.test'\nauth_method = 'retired-method'\nauth_method_source = 'pinned'"
    ).is_err());
}

#[test]
fn discovery_review_nested_auth_marker_cannot_claim_an_operator_pin() {
    let fixture = "url = 'https://example.test'\n[discovery]\nurl = 'https://example.test'\n\
        generation = 1\nauth_method = 'header'\nauth_method_source = 'pinned'";
    let profile: ServerConfig = toml::from_str(fixture).expect("profile remains readable");
    assert_eq!(profile.displayed_auth(), (Some(AuthMethod::Header), None));
    assert!(!profile.auth_method_is_trusted());
}

#[test]
fn server_name_for_hostname_shared_cases_preserve_selection_and_alias_order() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/server_urls.json"))
            .expect("valid shared cases");
    for case in cases["profile_bases"].as_array().expect("profile bases") {
        let mut config = Config::default();
        for name in ["z-alias", "a-alias"] {
            config.servers.insert(
                name.into(),
                ServerConfig {
                    url: case["base"].as_str().expect("base").into(),
                    ..ServerConfig::default()
                },
            );
        }
        let host = case["hostname"].as_str();
        assert_eq!(
            config.server_name_for_hostname(host.unwrap_or("example.test")),
            host.map(|_| "a-alias"),
            "{case}"
        );
    }
    let mut config = Config::default();
    for (name, url) in [
        ("z", "https://example.test:8443/one"),
        ("a", "http://example.test:8080/two"),
    ] {
        config.servers.insert(
            name.into(),
            ServerConfig {
                url: url.into(),
                ..ServerConfig::default()
            },
        );
    }
    assert_eq!(config.server_name_for_hostname("example.test"), Some("a"));
    assert_eq!(config.server_name_for_hostname("EXAMPLE.test"), None);
}

#[test]
fn profile_endpoint_shared_cases_preserve_lexical_identity() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/fixtures/server_urls.json"))
            .expect("valid shared cases");
    for case in cases["endpoints"].as_array().expect("endpoint pairs") {
        let mut server = ServerConfig {
            url: case["left"].as_str().expect("left").into(),
            ..ServerConfig::default()
        };
        let right = case["right"].as_str().expect("right");
        let equal = case["equal"].as_bool().expect("equal");
        assert_eq!(server.matches_endpoint(right), equal, "{case}");
        assert_eq!(server.discovery_mut(right).is_some(), equal, "{case}");
        assert_eq!(server.discovery_for(right).is_some(), equal, "{case}");
    }
}
