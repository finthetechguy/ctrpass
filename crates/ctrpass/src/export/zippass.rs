//! ZipPass: a zip of messages to share, each stored as `<title>/_<id>`.

use std::io::{Cursor, Read, Write};
use std::path::Path;

use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::source::{Found, Source};
use crate::Error;
use crate::cec::container::{Container, MAX_TOTAL};
use crate::store::{Mailbox, Store, disk, message_file_name};

/// How a zip file starts.
pub const MAGIC: &[u8; 4] = b"PK\x03\x04";

const ENTRY_LIMIT: usize = 20_000;
const TOTAL_LIMIT: usize = 64 << 20;

fn zip_error(e: ZipError) -> Error {
    Error::Format(format!("zip file: {e}"))
}

/// The outbox messages that can be shared, which are the ones an exchange would send.
pub fn shareable(store: &Store, title: Option<u32>) -> Result<Vec<Container>, Error> {
    Ok(store
        .messages(title, Some(Mailbox::Outbox))?
        .into_iter()
        .map(|s| s.container)
        .filter(|c| crate::exchange::servable(store, c))
        .collect())
}

/// Writes the messages to `dest`, leaving it untouched when there are none.
pub fn write(messages: &[Container], dest: &Path) -> Result<usize, Error> {
    if messages.is_empty() {
        return Ok(0);
    }
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for c in messages {
        let name = format!("{:08x}/{}", c.title(), message_file_name(c.message_id()));
        zip.start_file(name, options).map_err(zip_error)?;
        zip.write_all(c.as_bytes())?;
    }
    let data = zip.finish().map_err(zip_error)?.into_inner();
    disk::write_atomic(&std::path::absolute(dest)?, &data)?;
    Ok(messages.len())
}

/// Checks one entry's name and contents against each other.
fn message(name: &str, data: &[u8]) -> Result<Container, String> {
    let (title, file) = name
        .split_once('/')
        .filter(|(t, _)| t.len() == 8 && t.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("not a title folder and message file")?;
    let c = Container::parse(data).map_err(|e| e.to_string())?;
    if u32::from_str_radix(title, 16).ok() != Some(c.title()) {
        return Err(format!("belongs to title {:08X}", c.title()));
    }
    if file != message_file_name(c.message_id()) {
        return Err("message ID does not match the file name".into());
    }
    Ok(c)
}

/// Reads the messages in a ZipPass file, listing the entries that are not usable.
pub fn read(data: &[u8]) -> Result<Source, Error> {
    let mut zip = ZipArchive::new(Cursor::new(data)).map_err(zip_error)?;
    if zip.len() > ENTRY_LIMIT {
        return Err(Error::Format(format!(
            "zip file holds more than {ENTRY_LIMIT} entries"
        )));
    }
    let mut src = Source {
        shared: true,
        ..Source::default()
    };
    let mut total = 0;
    for i in 0..zip.len() {
        let name = zip.name_for_index(i).unwrap_or_default().to_string();
        if name.ends_with('/') {
            continue;
        }
        let mut data = Vec::new();
        // The declared size is not trusted, so reading stops just past the largest message.
        let read = zip
            .by_index(i)
            .map_err(|e| e.to_string())
            .and_then(|entry| {
                entry
                    .take(MAX_TOTAL as u64 + 1)
                    .read_to_end(&mut data)
                    .map_err(|e| e.to_string())
            });
        total += data.len();
        if total > TOTAL_LIMIT {
            return Err(Error::Format("zip file unpacks to too much data".into()));
        }
        match read.and_then(|_| message(&name, &data)) {
            Ok(container) => src.messages.push(Found {
                container,
                mailbox: Some(Mailbox::Inbox),
                path: name,
            }),
            Err(why) => src.skipped.push((name, why)),
        }
    }
    Ok(src)
}
