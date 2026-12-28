use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;

use serde::Serialize;

use crate::error::{io_with_context, BzrError, Result};
use crate::output::writers::Writers;
use crate::types::bug::UpdateRecord;

#[derive(Serialize)]
struct Header<'a> {
    version: u8,
    server: &'a str,
    ids: Vec<u64>,
}

#[derive(Default)]
pub(in crate::commands::bug) struct ReceiptFile {
    pub(super) writer: Option<Box<dyn Write + Send>>,
    failure: Option<Box<BzrError>>,
}

fn line(writer: &mut dyn Write, value: &impl Serialize) -> io::Result<()> {
    let json = serde_json::to_string(value)?;
    let mut data = crate::output::escape_json_bidi(&json);
    data.push('\n');
    writer.write_all(data.as_bytes())?;
    writer.flush()
}

impl ReceiptFile {
    pub(in crate::commands::bug) fn open(
        path: Option<&Path>,
        server: &str,
        ids: impl Iterator<Item = u64>,
    ) -> Result<Self> {
        let Some(path) = path else {
            return Ok(Self::default());
        };
        crate::server_url::refuse_login(server, "Server URL", None)?;
        if server.is_empty() || server.contains(['?', '#']) {
            return Err(BzrError::input(
                "Use a nonempty server URL without query or fragment for --receipt-file".into(),
            ));
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(path).map_err(|e| {
            io_with_context(
                "Cannot create --receipt-file. Choose a new writable path",
                &e,
            )
        })?;
        let header = Header {
            version: 1,
            server,
            ids: ids.collect(),
        };
        Self::start(Box::new(file), &header)
    }

    fn start(mut writer: Box<dyn Write + Send>, header: &Header<'_>) -> Result<Self> {
        line(&mut writer, header).map_err(|e| {
            io_with_context(
                "Cannot write receipt header. Check free space and use a new file",
                &e,
            )
        })?;
        Ok(Self {
            writer: Some(writer),
            failure: None,
        })
    }

    pub(super) fn record(&mut self, id: u64, record: &UpdateRecord, w: &mut Writers<'_>) {
        let Some(writer) = &mut self.writer else {
            return;
        };
        if let Err(e) = line(writer, record) {
            let message = format!(
                "Receipt for bug #{id} may be missing. Check storage and bug history. \
                 Do not retry the update."
            );
            let _ = writeln!(w.err, "warning: {message}");
            self.failure = Some(Box::new(io_with_context(message, &e)));
        }
    }

    pub(super) fn failed(&self) -> bool {
        self.failure.is_some()
    }

    pub(super) fn finish(self) -> Result<()> {
        self.failure.map_or(Ok(()), |error| Err(*error))
    }
}

#[cfg(test)]
#[path = "receipt_file_tests.rs"]
mod tests;
