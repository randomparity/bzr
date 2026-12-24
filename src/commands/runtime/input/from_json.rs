use serde::de::DeserializeOwned;

use crate::error::{BzrError, Result};

#[derive(Debug)]
pub(crate) enum JsonOneOrMany<T> {
    One(Box<T>),
    Many(Vec<T>),
}

pub(crate) fn read_object_or_default<T: DeserializeOwned + Default>(
    arg: Option<&str>,
) -> Result<T> {
    let Some(arg) = arg else {
        return Ok(T::default());
    };
    let raw = read_raw(arg)?;
    parse_object(&raw)
}

pub(crate) fn read_one_or_many<T: DeserializeOwned>(arg: &str) -> Result<JsonOneOrMany<T>> {
    let raw = read_raw(arg)?;
    parse_one_or_many(&raw)
}

/// A supplied CLI option takes precedence over the JSON field.
pub(crate) fn overlay<T>(cli: Option<impl Into<T>>, json: Option<T>) -> Option<T> {
    cli.map(Into::into).or(json)
}

pub(crate) fn required_string(value: Option<String>, field: &str) -> Result<String> {
    let flag = field.replace('_', "-");
    value.ok_or_else(|| {
        BzrError::input_field(
            format!("--from-json: '{field}' is required (set it in the JSON or via --{flag})"),
            field,
            None,
        )
    })
}

/// Take the target from the command line or from the JSON, never from both.
pub(crate) fn resolve_target<T>(
    positional: Option<impl Into<T>>,
    json: Option<T>,
    conflict: &str,
    missing: &str,
) -> Result<T> {
    match (positional, json) {
        (Some(_), Some(_)) => Err(BzrError::input(conflict.into())),
        (Some(value), None) => Ok(value.into()),
        (None, Some(value)) => Ok(value),
        (None, None) => Err(BzrError::input(missing.into())),
    }
}

fn read_raw(arg: &str) -> Result<String> {
    if arg == "-" {
        crate::commands::runtime::shared::read_stdin_to_string("read --from-json from stdin")
    } else {
        crate::commands::runtime::shared::read_file_with_context(
            std::path::Path::new(arg),
            "--from-json",
        )
    }
}

fn parse_object<T: DeserializeOwned>(raw: &str) -> Result<T> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|e| {
        BzrError::input_field(
            format!("--from-json: invalid JSON: {e}"),
            "--from-json",
            None,
        )
    })?;
    match value {
        serde_json::Value::Object(_) => serde_json::from_value(value)
            .map_err(|e| BzrError::input_field(format!("--from-json: {e}"), "--from-json", None)),
        _ => Err(BzrError::input_field(
            "--from-json expects a JSON object".into(),
            "--from-json",
            None,
        )),
    }
}

pub(crate) fn parse_one_or_many<T: DeserializeOwned>(raw: &str) -> Result<JsonOneOrMany<T>> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|e| {
        BzrError::input_field(
            format!("--from-json: invalid JSON: {e}"),
            "--from-json",
            None,
        )
    })?;
    match value {
        serde_json::Value::Object(_) => {
            let one = serde_json::from_value(value).map_err(|e| {
                BzrError::input_field(format!("--from-json: {e}"), "--from-json", None)
            })?;
            Ok(JsonOneOrMany::One(Box::new(one)))
        }
        serde_json::Value::Array(items) => {
            let entries = items
                .into_iter()
                .enumerate()
                .map(|(i, v)| {
                    serde_json::from_value(v).map_err(|e| {
                        BzrError::input_field(
                            format!("--from-json item {i}: {e}"),
                            "--from-json",
                            None,
                        )
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(JsonOneOrMany::Many(entries))
        }
        _ => Err(BzrError::input_field(
            "--from-json expects a JSON object or an array of objects".into(),
            "--from-json",
            None,
        )),
    }
}
