#![expect(clippy::unwrap_used)]

use super::*;
use crate::types::output::OutputFormat;
use crate::types::transport::ApiMode;

#[test]
fn server_getter_returns_configured_value() {
    let ctx = CommandContext::new(Some("prod"), OutputFormat::Table, None);
    assert_eq!(ctx.server(), Some("prod"));
}

#[test]
fn server_getter_returns_none_when_not_set() {
    let ctx = CommandContext::new(None, OutputFormat::Table, None);
    assert!(ctx.server().is_none());
}

#[test]
fn assume_yes_getter_returns_true_when_set() {
    let ctx = CommandContext::new(None, OutputFormat::Table, None).with_assume_yes(true);
    assert!(ctx.assume_yes());
}

#[test]
fn assume_yes_getter_returns_false_by_default() {
    let ctx = CommandContext::new(None, OutputFormat::Table, None);
    assert!(!ctx.assume_yes());
}

#[test]
fn assume_yes_getter_returns_false_when_explicitly_set_false() {
    let ctx = CommandContext::new(None, OutputFormat::Table, None).with_assume_yes(false);
    assert!(!ctx.assume_yes());
}

#[test]
fn retry_max_getter_returns_configured_value() {
    let ctx = CommandContext::new(None, OutputFormat::Table, None).with_retry_max(3);
    assert_eq!(ctx.retry_max(), 3);
}

#[test]
fn retry_max_getter_returns_zero_by_default() {
    let ctx = CommandContext::new(None, OutputFormat::Table, None);
    assert_eq!(ctx.retry_max(), 0);
}

#[test]
fn retry_max_getter_distinguishes_nonzero_from_zero() {
    let ctx_default = CommandContext::new(None, OutputFormat::Table, None);
    let ctx_one = CommandContext::new(None, OutputFormat::Table, None).with_retry_max(1);
    let ctx_five = CommandContext::new(None, OutputFormat::Table, None).with_retry_max(5);
    assert_eq!(ctx_default.retry_max(), 0);
    assert_eq!(ctx_one.retry_max(), 1);
    assert_eq!(ctx_five.retry_max(), 5);
    assert_ne!(ctx_one.retry_max(), ctx_five.retry_max());
}

#[test]
fn with_server_override_changes_server() {
    let ctx = CommandContext::new(Some("prod"), OutputFormat::Table, None);
    let ctx2 = ctx.with_server(Some("staging"));
    assert_eq!(ctx2.server(), Some("staging"));
}

#[test]
fn with_server_override_clears_server() {
    let ctx = CommandContext::new(Some("prod"), OutputFormat::Table, None);
    let ctx2 = ctx.with_server(None);
    assert!(ctx2.server().is_none());
}

#[test]
fn api_mode_getter_returns_configured_value() {
    let ctx = CommandContext::new(None, OutputFormat::Table, Some(ApiMode::Rest));
    assert_eq!(ctx.api(), Some(ApiMode::Rest));
}

#[test]
#[expect(
    clippy::expect_used,
    reason = "the configuration is a literal test fixture"
)]
fn credential_command_rechecks_implicit_selection_in_the_trusted_config() {
    use crate::config::Config;
    let trusted: Config = toml::from_str(
        r#"
default_server = "ordinary"
[servers.ordinary]
url = "https://ordinary.example.test"
[servers.work]
url = "https://work.example.test"
[servers.other]
url = "https://ordinary.example.test/other"
[queries.triage]
server = "ordinary"
"#,
    )
    .expect("valid test config");
    let ctx = CommandContext::new(None, OutputFormat::Json, None);
    for origin in [
        InferredServer::UrlHost("ordinary.example.test".into()),
        InferredServer::SavedQuery("triage".into()),
    ] {
        let old = ctx.with_server_selection(Some("work"), origin.clone());
        assert!(old.verify_inferred_server(&trusted).is_err());
        let correct = ctx.with_server_selection(Some("ordinary"), origin.clone());
        assert!(correct.verify_inferred_server(&trusted).is_ok());
        let explicit = ctx
            .with_server(Some("work"))
            .with_server_selection(Some("ordinary"), origin);
        assert!(explicit.verify_inferred_server(&trusted).is_ok());
    }
    let missing = ctx.with_server_selection(None, InferredServer::SavedQuery("gone".into()));
    assert!(missing.verify_inferred_server(&trusted).is_err());
}

#[test]
fn no_input_environment_values_and_precedence() {
    for value in ["1", "true", "TRUE", "yes", "on"] {
        assert!(super::resolve_no_input(false, Some(value.as_ref())).unwrap());
    }
    for value in ["", "0", "false", "FALSE", "no", "off"] {
        assert!(!super::resolve_no_input(false, Some(value.as_ref())).unwrap());
    }
    assert!(!super::resolve_no_input(false, None).unwrap());
    assert!(super::resolve_no_input(true, Some("invalid".as_ref())).unwrap());
    let error = super::resolve_no_input(false, Some("invalid".as_ref())).unwrap_err();
    assert_eq!(error.exit_code(), 7);
    assert!(error.to_string().contains("BZR_NO_INPUT"));
    let context = CommandContext::new(None, OutputFormat::Json, None).with_no_input(true);
    assert!(context.with_server(Some("other")).no_input());
}

#[cfg(unix)]
#[test]
fn no_input_invalid_unicode_is_rejected_unless_flag_wins() {
    use std::os::unix::ffi::OsStringExt;
    let value = std::ffi::OsString::from_vec(vec![0xff]);
    assert_eq!(
        super::resolve_no_input(false, Some(&value))
            .unwrap_err()
            .exit_code(),
        7
    );
    assert!(super::resolve_no_input(true, Some(&value)).unwrap());
}

#[test]
fn environment_server_selection_preserves_provenance() {
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_environment_server(Some("fallback".into()));
    assert_eq!(ctx.selected_server().unwrap(), Some("fallback"));
    assert_eq!(ctx.server(), None);
    let inferred =
        ctx.with_server_selection(Some("inferred"), InferredServer::SavedQuery("q".into()));
    assert_eq!(inferred.selected_server().unwrap(), Some("inferred"));
    let explicit = ctx
        .with_server(Some("explicit"))
        .with_server_selection(Some("inferred"), InferredServer::SavedQuery("q".into()));
    assert_eq!(explicit.selected_server().unwrap(), Some("explicit"));

    let unbound = ctx.with_server_selection(None, InferredServer::SavedQuery("q".into()));
    let mut config = Config::default();
    config
        .queries
        .insert("q".into(), crate::types::query::SavedQuery::default());
    assert_eq!(unbound.selected_server().unwrap(), Some("fallback"));
    assert!(unbound.verify_inferred_server(&config).is_ok());
    config.queries.get_mut("q").unwrap().server = Some("fallback".into());
    assert!(unbound.verify_inferred_server(&config).is_err());

    let unmatched =
        ctx.with_server_selection(None, InferredServer::UrlHost("new.example.test".into()));
    assert!(unmatched.verify_inferred_server(&config).is_ok());
    config.servers.insert(
        "fallback".into(),
        crate::config::ServerConfig {
            url: "https://new.example.test".into(),
            ..Default::default()
        },
    );
    assert!(unmatched.verify_inferred_server(&config).is_err());
}

#[test]
fn environment_server_empty_is_absent_and_inline_ignores_inference() {
    for value in [None, Some("".into())] {
        let ctx =
            CommandContext::new(None, OutputFormat::Json, None).with_environment_server(value);
        assert_eq!(ctx.selected_server().unwrap(), None);
    }
    let ctx = CommandContext::new(None, OutputFormat::Json, None)
        .with_environment_server(Some("fallback".into()))
        .with_inline_server(Some(InlineServer {
            url: "https://inline.example.test".into(),
            api_key_env: None,
            email: None,
            tls: crate::commands::runtime::invocation::InlineTlsOptions::default(),
        }))
        .with_server_selection(Some("inferred"), InferredServer::SavedQuery("q".into()));
    assert_eq!(ctx.selected_server().unwrap(), None);
    assert!(ctx.verify_inferred_server(&Config::default()).is_ok());
}
