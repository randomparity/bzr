#![expect(clippy::unwrap_used)]

use crate::types::ProgressFormat;

#[test]
fn page_event_emits_compact_ndjson_line() {
    let mut buf: Vec<u8> = Vec::new();
    super::page_event(Some(ProgressFormat::Ndjson), &mut buf, 2, 100);
    assert_eq!(
        String::from_utf8(buf).unwrap(),
        "{\"event\":\"page\",\"n\":2,\"fetched\":100}\n"
    );
}

#[test]
fn batch_event_emits_cumulative_counts() {
    let mut buf: Vec<u8> = Vec::new();
    super::batch_event(
        Some(ProgressFormat::Ndjson),
        &mut buf,
        &super::BatchProgress {
            n: 3,
            total: 10,
            ok: 2,
            failed: 1,
        },
    );
    assert_eq!(
        String::from_utf8(buf).unwrap(),
        "{\"event\":\"batch\",\"n\":3,\"total\":10,\"ok\":2,\"failed\":1}\n"
    );
}

#[test]
fn done_event_emits_fetched() {
    let mut buf: Vec<u8> = Vec::new();
    super::done_event(Some(ProgressFormat::Ndjson), &mut buf, 500);
    assert_eq!(
        String::from_utf8(buf).unwrap(),
        "{\"event\":\"done\",\"fetched\":500}\n"
    );
}

#[test]
fn error_event_emits_type_and_exit_code() {
    let mut buf: Vec<u8> = Vec::new();
    super::error_event(Some(ProgressFormat::Ndjson), &mut buf, "http", 5);
    assert_eq!(
        String::from_utf8(buf).unwrap(),
        "{\"event\":\"error\",\"error_type\":\"http\",\"exit_code\":5}\n"
    );
}

#[test]
fn none_mode_writes_nothing() {
    let mut buf: Vec<u8> = Vec::new();
    super::page_event(None, &mut buf, 1, 1);
    super::batch_event(
        None,
        &mut buf,
        &super::BatchProgress {
            n: 1,
            total: 1,
            ok: 1,
            failed: 0,
        },
    );
    super::done_event(None, &mut buf, 1);
    super::error_event(None, &mut buf, "io", 6);
    assert!(buf.is_empty(), "None mode must emit nothing");
}

#[test]
fn truncated_metadata_event_is_automatic() {
    use crate::output::pagination::{PageMetadata, ResultMetadata};
    let mut bytes = Vec::new();
    let meta = ResultMetadata::Search(PageMetadata::new(true, Some(2), Some(10)));
    super::truncated_event(&meta, &mut bytes);
    let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        value,
        serde_json::json!({"event":"truncated","truncated":true,"limit":2,"offset":10,"next_offset":12})
    );
    assert_eq!(String::from_utf8(bytes).unwrap().lines().count(), 1);
}

/// Neither match has a wildcard, so a new event or metadata shape does not compile until it
/// has a name here. Add it to `events` too: only that list is compared with the schema.
#[test]
fn published_schema_lists_every_event() {
    use super::ProgressEvent;
    use crate::output::pagination::{PageMetadata, ResultMetadata};

    let branch = |event: &ProgressEvent<'_>| match event {
        ProgressEvent::Truncated { metadata } => match metadata {
            ResultMetadata::Search(_) => "truncated_search",
            ResultMetadata::Categories { .. } => "truncated_categories",
            ResultMetadata::Links { .. } => "truncated_links",
        },
        ProgressEvent::Page { .. } => "page_event",
        ProgressEvent::Batch { .. } => "batch_event",
        ProgressEvent::Done { .. } => "done_event",
        ProgressEvent::Error { .. } => "error_event",
    };
    let page = PageMetadata::new(true, Some(1), None);
    let metadata = [
        ResultMetadata::Search(page),
        ResultMetadata::Categories {
            truncated: true,
            categories: std::collections::BTreeMap::new(),
        },
        ResultMetadata::Links {
            truncated: true,
            limit: 1,
        },
    ];
    let mut events: Vec<_> = metadata
        .iter()
        .map(|metadata| ProgressEvent::Truncated { metadata })
        .collect();
    events.extend([
        ProgressEvent::Page { n: 1, fetched: 0 },
        ProgressEvent::Batch {
            n: 1,
            total: 1,
            ok: 1,
            failed: 0,
        },
        ProgressEvent::Done { fetched: 0 },
        ProgressEvent::Error {
            error_type: "api",
            exit_code: 4,
        },
    ]);

    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../../schemas/progress-event.json")).unwrap();
    let listed: Vec<_> = schema["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["$ref"].as_str().unwrap().to_owned())
        .collect();
    let expected: Vec<_> = events
        .iter()
        .map(|event| format!("#/$defs/{}", branch(event)))
        .collect();
    assert_eq!(listed, expected);
    for event in &events {
        let value = serde_json::to_value(event).unwrap();
        assert_eq!(
            schema["$defs"][branch(event)]["properties"]["event"]["const"],
            value["event"]
        );
    }
}
