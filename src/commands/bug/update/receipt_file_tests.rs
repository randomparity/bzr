#![expect(clippy::unwrap_used)]

use std::io::{self, Write};

use super::{Header, ReceiptFile};

#[test]
fn receipt_file_refuses_missing_or_sensitive_server_identity() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal");
    for server in [
        "",
        "https://user:secret@example.org",
        "https://example.org/bugs?key=secret",
        "https://example.org/bugs#secret",
    ] {
        let error = ReceiptFile::open(Some(&path), server, [1].into_iter())
            .err()
            .unwrap();
        assert_eq!(error.exit_code(), 7);
        assert!(!error.to_string().contains("secret"));
        assert!(!path.exists());
    }
}

#[test]
fn receipt_file_preserves_the_installation_path_and_port() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("journal");
    let endpoint = "https://Example.org:8443/bugs";
    ReceiptFile::open(Some(&path), endpoint, [5, 2].into_iter()).unwrap();
    let header: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        header,
        serde_json::json!({"version":1,"server":endpoint,"ids":[5,2]})
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
    }
}

#[cfg(unix)]
#[test]
fn receipt_file_refuses_a_dangling_symlink() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("link");
    let target = dir.path().join("missing");
    std::os::unix::fs::symlink(&target, &path).unwrap();
    let error = ReceiptFile::open(Some(&path), "https://example.org", [1].into_iter())
        .err()
        .unwrap();
    assert_eq!(error.exit_code(), 6);
    assert!(!target.exists());
}

struct HeaderFault {
    remaining: usize,
}

impl Write for HeaderFault {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.remaining == 0 {
            return Err(io::Error::other("storage full"));
        }
        let count = self.remaining.min(buf.len());
        self.remaining -= count;
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("flush failed"))
    }
}

#[test]
fn receipt_file_header_must_write_and_flush_before_mutation() {
    let header = Header {
        version: 1,
        server: "https://example.org",
        ids: vec![7],
    };
    for (remaining, message) in [(3, "storage full"), (usize::MAX, "flush failed")] {
        let writer = Box::new(HeaderFault { remaining });
        let error = ReceiptFile::start(writer, &header).err().unwrap();
        assert_eq!(error.exit_code(), 6);
        assert!(error.to_string().contains(message));
    }
}
