#![expect(clippy::unwrap_used)]

use std::io::Write;
use std::path::Path;

use super::{
    guess_content_type, prepare_attachment_params, preview_attachment, AttachmentInput,
    AttachmentPreview,
};

fn tmp_file(name: &str, contents: &[u8]) -> tempfile::TempPath {
    let mut f = tempfile::Builder::new()
        .prefix("bzr-att-")
        .suffix(name)
        .tempfile()
        .unwrap();
    f.write_all(contents).unwrap();
    f.into_temp_path()
}

#[test]
fn summary_defaults_to_filename_when_absent() {
    let path = tmp_file(".log", b"hello");
    let (params, size) = prepare_attachment_params(AttachmentInput {
        file: &path,
        summary: None,
        content_type: None,
        is_patch: false,
        is_private: false,
        comment: None,
        flags: vec![],
    })
    .unwrap();
    assert_eq!(params.summary, params.file_name);
    assert_eq!(size, 5);
}

#[test]
fn empty_summary_falls_back_to_filename() {
    let path = tmp_file(".txt", b"x");
    let (params, _) = prepare_attachment_params(AttachmentInput {
        file: &path,
        summary: Some("   "),
        content_type: None,
        is_patch: false,
        is_private: false,
        comment: None,
        flags: vec![],
    })
    .unwrap();
    assert_eq!(params.summary, params.file_name);
}

#[test]
fn explicit_summary_and_content_type_win() {
    let path = tmp_file(".bin", b"data");
    let (params, _) = prepare_attachment_params(AttachmentInput {
        file: &path,
        summary: Some("boot trace"),
        content_type: Some("application/x-custom"),
        is_patch: false,
        is_private: true,
        comment: Some("see attached".into()),
        flags: vec![],
    })
    .unwrap();
    assert_eq!(params.summary, "boot trace");
    assert_eq!(params.content_type, "application/x-custom");
    assert!(params.is_private);
    assert_eq!(params.comment.as_deref(), Some("see attached"));
}

#[test]
fn patch_defaults_content_type_to_text_plain() {
    let path = tmp_file(".unknownext", b"diff");
    let (params, _) = prepare_attachment_params(AttachmentInput {
        file: &path,
        summary: None,
        content_type: None,
        is_patch: true,
        is_private: false,
        comment: None,
        flags: vec![],
    })
    .unwrap();
    assert_eq!(params.content_type, "text/plain");
    assert!(params.is_patch);
}

#[test]
fn missing_file_is_io_error_naming_the_path() {
    let err = prepare_attachment_params(AttachmentInput {
        file: Path::new("/nonexistent/bzr/does-not-exist.log"),
        summary: None,
        content_type: None,
        is_patch: false,
        is_private: false,
        comment: None,
        flags: vec![],
    })
    .unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("does-not-exist.log"), "message was: {msg}");
}

#[test]
fn guess_content_type_known_and_unknown() {
    assert_eq!(guess_content_type("x.rs"), "text/plain");
    assert_eq!(guess_content_type("a.PNG"), "image/png");
    assert_eq!(guess_content_type("noext"), "application/octet-stream");
    assert_eq!(
        guess_content_type("a.unknownext"),
        "application/octet-stream"
    );
}

fn preview(file: &Path) -> crate::error::Result<AttachmentPreview> {
    preview_attachment(&AttachmentInput {
        file,
        summary: None,
        content_type: None,
        is_patch: false,
        is_private: false,
        comment: None,
        flags: vec![],
    })
}

#[test]
fn preview_reports_what_the_upload_would_send() {
    for contents in [&b"hello"[..], b""] {
        let path = tmp_file(".log", contents);
        let preview = preview(&path).unwrap();
        assert_eq!(preview.metadata.content_type, "text/plain");
        assert_eq!(preview.metadata.summary, preview.metadata.file_name);
        assert_eq!(preview.size, contents.len() as u64);
    }
}

/// Reading 1 TiB into memory would fail, so a preview that succeeds did not.
#[cfg(unix)]
#[test]
fn preview_does_not_load_a_large_file() {
    let path = tmp_file(".img", b"");
    let len = 1 << 40;
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(len)
        .unwrap();
    assert_eq!(preview(&path).unwrap().size, len);
}

/// Files under `/proc` are regular files whose metadata size is 0.
#[cfg(target_os = "linux")]
#[test]
fn preview_counts_a_source_without_a_metadata_size() {
    let path = Path::new("/proc/self/limits");
    assert_eq!(std::fs::metadata(path).unwrap().len(), 0);
    let expected = std::fs::read(path).unwrap().len() as u64;
    assert_eq!(preview(path).unwrap().size, expected);
}

#[test]
fn preview_fails_like_the_upload_for_an_unreadable_source() {
    let dir = tempfile::tempdir().unwrap();
    for source in [dir.path().to_path_buf(), dir.path().join("missing.log")] {
        let upload = prepare_attachment_params(AttachmentInput {
            file: &source,
            summary: None,
            content_type: None,
            is_patch: false,
            is_private: false,
            comment: None,
            flags: vec![],
        })
        .unwrap_err();
        let preview = preview(&source).unwrap_err();
        assert_eq!(preview.exit_code(), 6);
        assert_eq!(preview.to_string(), upload.to_string());
    }
}
