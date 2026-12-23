//! Result metadata shared by JSON envelopes and automatic NDJSON notices.

use std::collections::BTreeMap;

use serde::Serialize;

#[derive(Debug, Serialize)]
pub(crate) struct PageMetadata {
    pub(crate) truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    limit: Option<u32>,
    pub(crate) offset: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) next_offset: Option<u32>,
}

impl PageMetadata {
    /// Windows have already passed the search fetcher's checked arithmetic.
    pub(crate) fn new(truncated: bool, limit: Option<u32>, offset: Option<u32>) -> Self {
        let offset = offset.unwrap_or(0);
        let next_offset = if truncated {
            limit.and_then(|limit| offset.checked_add(limit))
        } else {
            None
        };
        Self {
            truncated,
            limit,
            offset,
            next_offset,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(crate) enum ResultMetadata {
    Search(PageMetadata),
    Categories {
        truncated: bool,
        categories: BTreeMap<&'static str, PageMetadata>,
    },
    Links {
        truncated: bool,
        limit: usize,
    },
}

impl ResultMetadata {
    pub(crate) fn truncated(&self) -> bool {
        match self {
            Self::Search(page) => page.truncated,
            Self::Categories { truncated, .. } | Self::Links { truncated, .. } => *truncated,
        }
    }
}

#[cfg(test)]
#[path = "pagination_tests.rs"]
mod tests;
