use crate::cli::PossibleDuplicatesArgs;
use crate::client::BugzillaClient;
use crate::commands::runtime::invocation::CommandContext;
use crate::commands::runtime::shared::connect_and_configure;
use crate::error::{BzrError, Result};
use crate::output::resources::bug::write_candidates;
use crate::output::writers::Writers;

pub(super) async fn handle(
    args: &PossibleDuplicatesArgs,
    ctx: &CommandContext,
    w: &mut Writers<'_>,
) -> Result<()> {
    if let Some(name) = &args.product {
        if name.trim().is_empty() {
            return Err(BzrError::input(
                "--product requires a nonblank product name".into(),
            ));
        }
        validate_xml(name, "product")?;
    }
    if let Some(id) = args.id {
        BugzillaClient::validate_xmlrpc_bug_id(id)?;
    }
    let direct = args
        .summary
        .as_deref()
        .map(searchable_summary)
        .transpose()?;
    let client = connect_and_configure(ctx).await?;
    if client.auth_mode() == crate::types::AuthMode::Token {
        return Err(BzrError::Auth(
            "bug possible-duplicates uses XML-RPC. Use an API key instead of a REST login token"
                .into(),
        ));
    }
    let summary = match (direct, args.id) {
        (Some(text), _) => text,
        (None, Some(id)) => searchable_summary(&client.duplicate_summary(id).await?)?,
        _ => return Err(BzrError::input("supply --summary or --id".into())),
    };
    let mut rows = client
        .possible_duplicates(&summary, args.product.as_deref())
        .await?;
    rows.retain(|row| Some(row.id) != args.id);
    write_candidates(&rows, ctx.format(), w.table_width(), w.out);
    Ok(())
}

fn validate_xml(text: &str, field: &str) -> Result<()> {
    if let Some(c) = text.chars().find(|&c| {
        matches!(c, '\u{fffe}' | '\u{ffff}') || (c < ' ' && !matches!(c, '\t' | '\n' | '\r'))
    }) {
        return Err(BzrError::input(format!(
            "remove {c:?} from the {field} to send it over XML-RPC"
        )));
    }
    Ok(())
}

fn searchable_summary(text: &str) -> Result<String> {
    // Bugzilla splits at whitespace and backspace. XML 1.0 cannot carry backspace.
    let summary = text.replace('\u{8}', " ");
    validate_xml(&summary, "summary")?;
    let searchable = summary.split_whitespace().any(|part| {
        part.trim_matches(|c: char| !regex_syntax::is_word_character(c))
            .chars()
            .count()
            > 2
    });
    if !searchable {
        return Err(BzrError::input(
            "summary is not searchable. Supply --summary with a word longer than two characters"
                .into(),
        ));
    }
    Ok(summary)
}

#[cfg(test)]
#[path = "possible_duplicates_tests.rs"]
mod tests;
