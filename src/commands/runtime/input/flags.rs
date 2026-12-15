use crate::error::{BzrError, Result};
use crate::output::escape_terminal_controls;
use crate::types::flag::{FlagStatus, FlagUpdate};

/// Structured field for flag parsing errors, for both `--flag` and
/// the `flags` key of structured input.
const FLAGS_FIELD: &str = "flags";

/// Parse flag strings like "review?(user@example.com)" or "review+" or "review-"
/// into `FlagUpdate` structs.
///
/// Syntax: `name[+-?X](requestee)`
///   - `name` is the flag type name
///   - `[+-?X]` is the status character (`X` clears the flag)
///   - `(requestee)` is optional, only valid with `?`
pub fn parse_flags(raw: &[String]) -> Result<Vec<FlagUpdate>> {
    let mut flags = Vec::new();
    for s in raw {
        let (name, status, requestee) = parse_single_flag(s)?;
        flags.push(FlagUpdate {
            name,
            status,
            requestee,
        });
    }
    Ok(flags)
}

fn parse_single_flag(s: &str) -> Result<(String, FlagStatus, Option<String>)> {
    // The status is the final character, or immediately before a requestee.
    let status_pos = status_position(s)
        .ok_or_else(|| flag_error(s, None, "must contain +, -, ?, or X (e.g. 'review?')"))?;

    let name = s[..status_pos].to_string();
    if name.is_empty() {
        return Err(flag_error(s, None, "flag name cannot be empty"));
    }

    let status = match s.as_bytes()[status_pos] {
        b'+' => FlagStatus::Grant,
        b'-' => FlagStatus::Deny,
        b'?' => FlagStatus::Request,
        b'X' => FlagStatus::Clear,
        _ => unreachable!("find() only matches +, -, ?, X"),
    };
    let requestee = parse_requestee(s, &name, status, &s[status_pos + 1..])?;
    Ok((name, status, requestee))
}

fn parse_requestee(
    s: &str,
    name: &str,
    status: FlagStatus,
    remainder: &str,
) -> Result<Option<String>> {
    let requestee = if remainder.starts_with('(') && remainder.ends_with(')') {
        if status != FlagStatus::Request {
            return Err(flag_error(
                name,
                Some(status),
                "requestee requires status '?' (or omit the requestee)",
            ));
        }
        let requestee = &remainder[1..remainder.len() - 1];
        if requestee.trim().is_empty() {
            return Err(flag_error(
                name,
                Some(status),
                "requestee cannot be blank (or omit the parentheses)",
            ));
        }
        Some(requestee.to_string())
    } else if remainder.is_empty() {
        None
    } else {
        return Err(flag_error(s, None, "requestee must be in parentheses"));
    };

    Ok(requestee)
}

/// Render either malformed input or the name preceding a parsed requestee.
/// A requestee can contain status characters (e.g. an email tag), so the
/// parser's last status candidate is unsafe as a display boundary.
fn flag_error(input: &str, requestee_status: Option<FlagStatus>, reason: &str) -> BzrError {
    let prefix = input.split_once('(').map_or(input, |(name, _)| name);
    let shown = if let Some(pos) = prefix.find('?') {
        &prefix[..=pos]
    } else if requestee_status.is_none() && prefix == input {
        // Without parentheses or a request marker, hide ambiguous trailing text.
        prefix
            .find(['+', '-', 'X'])
            .map_or(prefix, |pos| &prefix[..=pos])
    } else {
        prefix
    };
    let mut flag = escape_terminal_controls(shown);
    if shown.len() < input.len() {
        flag.push_str("([REDACTED])");
    }
    if let Some(status) = requestee_status {
        flag.push(status.to_char());
        flag.push_str("([REDACTED])");
    }
    BzrError::input_field(
        format!("invalid flag '{flag}': {reason}"),
        FLAGS_FIELD,
        Some(flag),
    )
}

fn status_position(s: &str) -> Option<usize> {
    let candidate = if s.ends_with(')') {
        s.rfind('(')
            .and_then(|open_pos| open_pos.checked_sub(1))
            .filter(|&pos| is_status_byte(s.as_bytes().get(pos).copied()))
    } else {
        s.char_indices()
            .next_back()
            .map(|(pos, _)| pos)
            .filter(|&pos| is_status_byte(s.as_bytes().get(pos).copied()))
    };

    candidate.or_else(|| s.rfind(['+', '-', '?', 'X']))
}

fn is_status_byte(byte: Option<u8>) -> bool {
    matches!(byte, Some(b'+' | b'-' | b'?' | b'X'))
}

#[cfg(test)]
#[path = "flags_tests.rs"]
mod tests;
