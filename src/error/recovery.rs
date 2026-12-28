//! Recovery evidence and whole-command replay proof.

use std::error::Error as _;

use super::{BzrError, HttpErrorKind};
use crate::cli::{
    AttachmentAction, BugAction, ClassificationAction, Cli, Commands, CommentAction,
    ComponentAction, FieldAction, GroupAction, ProductAction, ServerAction, UserAction,
};

impl BzrError {
    /// The classified cause, without HTTP response context. Hybrid failure keeps its identity.
    pub fn underlying(&self) -> &Self {
        match self {
            Self::BugUpdate { source, .. } | Self::HttpResponse { source, .. } => {
                source.underlying()
            }
            other => other,
        }
    }

    pub(crate) fn underlying_mut(&mut self) -> &mut Self {
        match self {
            Self::BugUpdate { source, .. } | Self::HttpResponse { source, .. } => {
                source.underlying_mut()
            }
            other => other,
        }
    }

    /// The classified API code; decoded XML-RPC missing/malformed sentinels return `None`.
    pub fn api_code(&self) -> Option<i64> {
        match self.underlying() {
            Self::Api { code, .. } => Some(*code),
            Self::XmlRpcFallback { source, .. } => source.api_code(),
            _ => None,
        }
    }

    /// The received HTTP status, when known.
    pub fn http_status(&self) -> Option<u16> {
        match self {
            Self::HttpResponse { status, .. } | Self::HttpStatus { status, .. } => Some(*status),
            Self::ResponseTooLarge { status, .. } => *status,
            Self::BugUpdate { source, .. } | Self::XmlRpcFallback { source, .. } => {
                source.http_status()
            }
            _ => None,
        }
    }

    pub(crate) fn with_http_response(
        self,
        status: u16,
        retry_after_secs: Option<u64>,
        kind: Option<HttpErrorKind>,
    ) -> Self {
        let retry_after_secs = retry_after_secs.filter(|_| status == 429 || status == 503);
        match self {
            Self::HttpResponse {
                source,
                kind: previous_kind,
                ..
            } => Self::HttpResponse {
                source,
                status,
                retry_after_secs,
                kind: kind.or(previous_kind),
            },
            source => Self::HttpResponse {
                source: Box::new(source),
                status,
                retry_after_secs,
                kind,
            },
        }
    }

    pub(crate) fn http_kind(&self) -> Option<HttpErrorKind> {
        match self {
            Self::Http(error) => Some(HttpErrorKind::from_error(error)),
            Self::HttpStatus { .. } => Some(HttpErrorKind::Request),
            Self::HttpResponse { source, kind, .. } => Some(
                kind.or_else(|| source.http_kind())
                    .unwrap_or(HttpErrorKind::Request),
            ),
            Self::BugUpdate { source, .. } | Self::XmlRpcFallback { source, .. } => {
                source.http_kind()
            }
            _ => None,
        }
    }

    pub(crate) fn is_transient(&self) -> bool {
        if self.is_fixed_refusal() {
            return false;
        }
        match self {
            Self::Http(error) => error.is_timeout() || error.is_connect(),
            Self::HttpStatus { status, .. } => crate::http::is_retryable_status(*status),
            Self::HttpResponse { status, .. } => {
                let transport = self.http_kind() == Some(HttpErrorKind::Timeout)
                    || self.http_kind() == Some(HttpErrorKind::Connect);
                transport || crate::http::is_retryable_status(*status)
            }
            Self::BugUpdate { source, .. } | Self::XmlRpcFallback { source, .. } => {
                source.is_transient()
            }
            _ => false,
        }
    }

    fn is_fixed_refusal(&self) -> bool {
        match self {
            Self::ResponseTooLarge { .. }
            | Self::PinMismatch { .. }
            | Self::IssuerChanged { .. } => true,
            Self::Http(error) => is_fixed_tls_failure(error.is_connect(), error.source()),
            Self::HttpResponse { source, .. }
            | Self::BugUpdate { source, .. }
            | Self::XmlRpcFallback { source, .. } => source.is_fixed_refusal(),
            _ => false,
        }
    }
}

fn is_fixed_tls_failure(
    is_connect: bool,
    cause: Option<&(dyn std::error::Error + 'static)>,
) -> bool {
    if !is_connect {
        return false;
    }
    let Some(cause) = cause else {
        return false;
    };
    let chain = super::format_error_chain(cause);
    crate::tls::error::looks_like_tls_error(&chain)
        || chain.contains("PIN_MISMATCH")
        || chain.contains("ISSUER_CHANGED")
}

fn has_known_inline_route(cli: &Cli) -> bool {
    let Some(base) = cli
        .server_url
        .as_deref()
        .and_then(|base| reqwest::Url::parse(base).ok())
    else {
        return false;
    };
    !cli.server_tls_pin_now
        && base.query().is_none()
        && base.fragment().is_none()
        && (base.scheme() == "http" || base.scheme() == "https")
}

pub(crate) fn is_replay_safe(cli: &Cli) -> bool {
    if !has_known_inline_route(cli) {
        return false;
    }
    match &cli.command {
        Commands::Bug {
            action: BugAction::View(args),
        } => !args.web,
        Commands::Bug {
            action: BugAction::Search(args),
        } => args.save_as.is_none() && args.from_url.is_none(),
        Commands::Bug {
            action:
                BugAction::List(_)
                | BugAction::My(_)
                | BugAction::Requests(_)
                | BugAction::History(_)
                | BugAction::Links(_)
                | BugAction::PossibleDuplicates(_)
                | BugAction::Adjacency(_),
        }
        | Commands::Comment {
            action: CommentAction::List { .. } | CommentAction::SearchTags { .. },
        }
        | Commands::Attachment {
            action: AttachmentAction::List { .. } | AttachmentAction::View { .. },
        }
        | Commands::Product {
            action: ProductAction::List { .. } | ProductAction::View { .. },
        }
        | Commands::Component {
            action: ComponentAction::List { .. } | ComponentAction::View { .. },
        }
        | Commands::User {
            action: UserAction::Search { .. },
        }
        | Commands::Group {
            action: GroupAction::View { .. } | GroupAction::ListUsers { .. },
        }
        | Commands::Field {
            action: FieldAction::Aliases { .. } | FieldAction::List { .. },
        }
        | Commands::Classification {
            action: ClassificationAction::List { .. } | ClassificationAction::View { .. },
        }
        | Commands::Server {
            action: ServerAction::Info { .. } | ServerAction::Capabilities { .. },
        }
        | Commands::Whoami { .. } => true,
        _ => false,
    }
}

#[cfg(test)]
#[path = "recovery_tests.rs"]
mod tests;
