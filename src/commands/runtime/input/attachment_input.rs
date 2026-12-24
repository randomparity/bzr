//! Shared attachment-preparation: read a file from disk and build the
//! [`UploadAttachmentParams`] for a `Bug.add_attachment` POST.
//!
//! Both `attachment upload` and the compound `bug create` path need the same
//! "read file → resolve summary → resolve content type → base64 params" logic;
//! it lives here so the two callers stay byte-for-byte consistent. An upload
//! preview resolves the same metadata without loading the file. The
//! content-type guess table is owned here too.

use std::path::Path;

use serde::Serialize;

use crate::error::{io_with_context, BzrError, Result};
use crate::types::attachment::UploadAttachmentParams;
use crate::types::flag::FlagUpdate;

/// Everything needed to prepare one attachment upload. Borrows where it can so
/// callers pass slices of already-parsed CLI/JSON input.
pub(crate) struct AttachmentInput<'a> {
    pub file: &'a Path,
    /// Attachment summary; an absent or whitespace-only value falls back to the
    /// filename.
    pub summary: Option<&'a str>,
    /// MIME type override; absent uses the patch default or the extension guess.
    pub content_type: Option<&'a str>,
    pub is_patch: bool,
    pub is_private: bool,
    /// Optional comment posted alongside the attachment.
    pub comment: Option<String>,
    pub flags: Vec<FlagUpdate>,
}

/// The attachment fields resolved from the file name and the options.
#[derive(Debug, Serialize)]
pub(crate) struct AttachmentMetadata {
    pub file_name: String,
    pub summary: String,
    pub content_type: String,
}

/// What an upload would send, with the file's size in place of its content.
#[derive(Debug, Serialize)]
pub(crate) struct AttachmentPreview {
    #[serde(flatten)]
    pub metadata: AttachmentMetadata,
    pub size: u64,
}

impl AttachmentInput<'_> {
    /// The summary defaults to the filename when not given (or given empty); the
    /// content type resolves explicit → patch (`text/plain`) → extension guess.
    fn metadata(&self) -> AttachmentMetadata {
        let file_name = self
            .file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_else(|| self.file.to_str().unwrap_or("attachment"))
            .to_string();
        let summary = match self.summary {
            Some(s) if !s.trim().is_empty() => s.to_string(),
            _ => file_name.clone(),
        };
        let content_type = match (self.content_type, self.is_patch) {
            (Some(explicit), _) if !explicit.trim().is_empty() => explicit.to_string(),
            (_, true) => "text/plain".to_string(),
            (_, false) => guess_content_type(&file_name).to_string(),
        };
        AttachmentMetadata {
            file_name,
            summary,
            content_type,
        }
    }
}

fn read_error(file: &Path, error: &std::io::Error) -> BzrError {
    io_with_context(
        format!("failed to read attachment upload file '{}'", file.display()),
        error,
    )
}

/// Describe the upload of `input.file` without loading its content. Fails like
/// [`prepare_attachment_params`] when the file cannot be opened.
pub(crate) fn preview_attachment(input: &AttachmentInput<'_>) -> Result<AttachmentPreview> {
    let size = source_size(input.file).map_err(|e| read_error(input.file, &e))?;
    Ok(AttachmentPreview {
        metadata: input.metadata(),
        size,
    })
}

/// The size of a regular file comes from its metadata. A pipe or device has no
/// size there and some pseudo-files report 0, so those are read and counted.
fn source_size(path: &Path) -> std::io::Result<u64> {
    let mut file = std::fs::File::open(path)?;
    let metadata = file.metadata()?;
    if metadata.is_file() && metadata.len() > 0 {
        return Ok(metadata.len());
    }
    std::io::copy(&mut file, &mut std::io::sink())
}

/// Read `input.file` and build the upload params plus the file's byte size.
///
/// A file that cannot be read is an I/O error naming the path.
pub(crate) fn prepare_attachment_params(
    input: AttachmentInput,
) -> Result<(UploadAttachmentParams, usize)> {
    let AttachmentMetadata {
        file_name,
        summary,
        content_type,
    } = input.metadata();
    let data = std::fs::read(input.file).map_err(|e| read_error(input.file, &e))?;
    let size = data.len();
    let params = UploadAttachmentParams {
        bug_id: 0,
        file_name,
        summary,
        content_type,
        data,
        flags: input.flags,
        is_private: input.is_private,
        comment: input.comment,
        is_patch: input.is_patch,
    };
    Ok((params, size))
}

/// Maps file extensions (compared case-insensitively) to their MIME type.
const CONTENT_TYPES: &[(&[&str], &str)] = &[
    (
        &[
            "txt", "log", "c", "h", "cpp", "rs", "py", "sh", "pl", "rb", "js", "ts",
        ],
        "text/plain",
    ),
    (&["html", "htm"], "text/html"),
    (&["json"], "application/json"),
    (&["xml"], "application/xml"),
    (&["pdf"], "application/pdf"),
    (&["png"], "image/png"),
    (&["jpg", "jpeg"], "image/jpeg"),
    (&["gif"], "image/gif"),
    (&["svg"], "image/svg+xml"),
    (&["gz", "tgz"], "application/gzip"),
    (&["zip"], "application/zip"),
    (&["tar"], "application/x-tar"),
    (&["patch", "diff"], "text/x-diff"),
];

/// Guess a MIME type from a filename extension, defaulting to
/// `application/octet-stream`.
pub(crate) fn guess_content_type(filename: &str) -> &'static str {
    let Some(ext) = Path::new(filename).extension().and_then(|ext| ext.to_str()) else {
        return "application/octet-stream";
    };
    for (extensions, content_type) in CONTENT_TYPES {
        if extensions.iter().any(|e| e.eq_ignore_ascii_case(ext)) {
            return content_type;
        }
    }
    "application/octet-stream"
}

#[cfg(test)]
#[path = "attachment_input_tests.rs"]
mod tests;
