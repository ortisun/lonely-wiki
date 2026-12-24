//! The documents as files: the path of a document is already the path of a file, and its
//! content is already the file, apart from an image and a file, which the wiki holds in base64.
//! It also writes them as one zip.
//!
//! Ports `apps/server/src/files.ts`. [`content_of`] and [`zip_of`] are built: `wiki` and
//! `mirror` ask the first for the bytes of a document, and the export asks the second.
//!
//! The Node server writes the zip with the package `fflate`. This file writes the same
//! archive by hand over `flate2`, which the server has already: the format of a zip without
//! encryption, without parts and without the 64-bit fields is three small tables. What it
//! keeps of `fflate`: the entries in the order of the documents, a name outside ASCII marked as
//! UTF-8, an image stored as it is and everything else deflated at level 6, version 2.0, and
//! no entry for a folder. The compressed bytes are not the ones of `fflate`, which compresses
//! with a program of its own; what they hold is the same.
//!
//! The address that this module owns, as `apps/server/src/app.ts` declares it:
//!
//! *   `GET /api/export`, for whoever signed in: every document that who asks may read, in one
//!     zip named after the day, `wiki-2026-12-24.zip`.

use std::collections::HashMap;
use std::io::Write as _;

use axum::Router;
use axum::extract::State;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse as _, Response};
use axum::routing::get;
use flate2::Compression;
use flate2::write::DeflateEncoder;
use lonely_wiki_core::{Kind, is_bytes};

use crate::db::{Day, Moment};
use crate::errors::{Error, Result};
use crate::passwords::{Clock, clock};
use crate::state::{AppState, Part};
use crate::view::View;

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new().route("/api/export", get(export))
}

/// The clock that names an export after its day. A test puts its own.
pub struct Today(pub Clock);

impl Part for Today {
    fn open(_: &AppState) -> Self {
        Self(clock())
    }
}

/// `GET /api/export`: every document that who asks may read, in one zip.
async fn export(State(state): State<AppState>, view: View) -> Result<Response> {
    let contents = view.contents().await?;
    // The compression is work for a thread that may be kept busy.
    let zip = tokio::task::spawn_blocking(move || {
        let documents: Vec<Leaf<'_>> = contents
            .iter()
            .map(|document| Leaf { path: &document.path, kind: document.kind, content: &document.content, updated_at: document.updated_at })
            .collect();
        zip_of(&documents)
    })
    .await
    .map_err(Error::internal)??;
    let day = Day::of(Moment((state.part::<Today>().0)())).0;
    let mut response = (StatusCode::OK, zip).into_response();
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/zip"));
    let name = format!("attachment; filename=\"wiki-{day}.zip\"");
    headers.insert(CONTENT_DISPOSITION, HeaderValue::from_str(&name).map_err(Error::internal)?);
    Ok(response)
}

/// The bytes of a document: its text, or what its base64 holds when it is an image or a file.
///
/// The base64 is read as `Buffer.from(content, "base64")` of Node reads it, which refuses
/// nothing: both alphabets are taken, a character of neither is skipped, the first `=` ends
/// the text, and letters that do not fill a byte at the end are dropped.
///
/// ```
/// use lonely_wiki_core::Kind;
/// use lonely_wiki_server::files::content_of;
/// assert_eq!(content_of(Some(Kind::File), "ZGF5LHNhbGVzCg=="), b"day,sales\n");
/// assert_eq!(content_of(Some(Kind::Page), "ZGF5"), b"ZGF5");
/// assert_eq!(content_of(Some(Kind::Image), "ZG F5\n_-=ZGF5"), [b'd', b'a', b'y', 0xff]);
/// ```
#[must_use]
pub fn content_of(kind: Option<Kind>, content: &str) -> Vec<u8> {
    if !is_bytes(kind) {
        return content.as_bytes().to_vec();
    }
    let mut bytes = Vec::with_capacity(content.len() / 4 * 3 + 2);
    let (mut bits, mut held) = (0_u32, 0_u32);
    for letter in content.bytes() {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => continue,
        };
        bits = (bits << 6 | u32::from(value)) & 0xffff;
        held += 6;
        if held >= 8 {
            held -= 8;
            bytes.push((bits >> held).to_le_bytes()[0]);
        }
    }
    bytes
}

/// A document with its content, as `wiki.contents()` gives each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Leaf<'d> {
    /// The path of the document, which is the name of its file.
    pub path: &'d str,
    /// What the document is.
    pub kind: Kind,
    /// Its content: text, or base64 for an image and a file.
    pub content: &'d str,
    /// When its current version was written: the time of the file.
    pub updated_at: Moment,
}

/// An entry of the archive, ready to be written twice: before its bytes, and in the directory.
struct Entry<'d> {
    name: &'d str,
    /// 8 for deflated, 0 for stored.
    method: u16,
    time: u32,
    crc: u32,
    size: u32,
    packed: Vec<u8>,
}

/// The time of a file as a zip keeps it: the day and the time on the clock, in two seconds.
/// A zip has no time zone. The Node server writes the time of its own clock on the wall, and
/// this one writes UTC, which is the same in a container.
fn time_of(moment: Moment) -> Result<u32> {
    let out_of_range = || Error::internal("date not in range 1980-2099");
    let Day(day) = Day::of(moment);
    let mut parts = day.splitn(3, '-').map(str::parse::<u32>);
    let (Some(Ok(year)), Some(Ok(month)), Some(Ok(day))) = (parts.next(), parts.next(), parts.next()) else {
        return Err(out_of_range());
    };
    if !(1980..=2099).contains(&year) {
        return Err(out_of_range());
    }
    let seconds = u32::try_from(moment.0.rem_euclid(86_400_000) / 1000).map_err(|_| out_of_range())?;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    Ok((year - 1980) << 25 | month << 21 | day << 16 | hours << 11 | minutes << 5 | seconds >> 1)
}

/// A length as the 32 bits that a zip gives it. `fflate` writes no 64-bit fields, and an
/// archive past them would not open: it is refused here.
fn length(bytes: usize) -> Result<u32> {
    u32::try_from(bytes).map_err(|_| Error::internal("The export is larger than a zip holds: 4 GiB."))
}

impl<'d> Entry<'d> {
    fn of(document: &Leaf<'d>) -> Result<Self> {
        if document.path.len() > usize::from(u16::MAX) {
            return Err(Error::internal("filename too long"));
        }
        let content = content_of(Some(document.kind), document.content);
        let mut crc = flate2::Crc::new();
        crc.update(&content);
        let (time, crc, size) = (time_of(document.updated_at)?, crc.sum(), length(content.len())?);
        // An image is compressed already.
        let (method, packed) = if document.kind == Kind::Image {
            (0, content)
        } else {
            let mut deflated = DeflateEncoder::new(Vec::with_capacity(content.len() / 2 + 16), Compression::new(6));
            deflated.write_all(&content)?;
            (8, deflated.finish()?)
        };
        Ok(Self { name: document.path, method, time, crc, size, packed })
    }

    /// What both headers of an entry say: the version to read it, its flags, how it is kept,
    /// its time, its checksum, its two sizes, and the lengths of its name and of what follows.
    fn describe(&self, out: &mut Vec<u8>) -> Result<()> {
        // Bit 11 says that the name is UTF-8. `fflate` sets it for a name outside ASCII only.
        let flags: u16 = if self.name.is_ascii() { 0 } else { 0x0800 };
        out.extend_from_slice(&20_u16.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&self.method.to_le_bytes());
        out.extend_from_slice(&self.time.to_le_bytes());
        out.extend_from_slice(&self.crc.to_le_bytes());
        out.extend_from_slice(&length(self.packed.len())?.to_le_bytes());
        out.extend_from_slice(&self.size.to_le_bytes());
        out.extend_from_slice(&u16::try_from(self.name.len()).unwrap_or(u16::MAX).to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes());
        Ok(())
    }
}

/// Every document that a viewer may read, in one zip. The work is done on the thread that
/// calls: an address calls it where waiting is allowed.
///
/// ```
/// use lonely_wiki_core::Kind;
/// use lonely_wiki_server::db::Moment;
/// use lonely_wiki_server::files::{Leaf, zip_of};
/// let page = Leaf { path: "Home.md", kind: Kind::Page, content: "# Home\n", updated_at: Moment(1_798_124_645_000) };
/// let zip = zip_of(&[page]).unwrap();
/// assert_eq!(&zip[..4], b"PK\x03\x04");
/// assert_eq!(&zip[30..37], b"Home.md");
/// ```
///
/// # Errors
/// When a document was written before 1980 or after 2099, which a zip cannot say, when a path
/// is longer than 65,535 bytes, and when the archive would pass 4 GiB or 65,535 entries.
pub fn zip_of(documents: &[Leaf<'_>]) -> Result<Vec<u8>> {
    // `fflate` takes the files as an object whose keys are the paths, so a path that comes
    // twice is one entry: at the place of the first, with the content of the last.
    let mut places: HashMap<&str, usize> = HashMap::new();
    let mut kept: Vec<&Leaf> = Vec::new();
    for document in documents {
        if let Some(place) = places.get(document.path) {
            kept[*place] = document;
        } else {
            places.insert(document.path, kept.len());
            kept.push(document);
        }
    }
    let entries = kept.into_iter().map(Entry::of).collect::<Result<Vec<_>>>()?;
    let count = u16::try_from(entries.len()).map_err(|_| Error::internal("The export has more files than a zip holds: 65,535."))?;

    let mut out = Vec::with_capacity(entries.iter().map(|entry| entry.packed.len() + 2 * entry.name.len() + 76).sum::<usize>() + 22);
    let mut starts = Vec::with_capacity(entries.len());
    for entry in &entries {
        starts.push(length(out.len())?);
        out.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
        entry.describe(&mut out)?;
        out.extend_from_slice(entry.name.as_bytes());
        out.extend_from_slice(&entry.packed);
    }
    let directory = length(out.len())?;
    for (entry, start) in entries.iter().zip(starts) {
        out.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
        // Made by version 2.0, on no system in particular.
        out.extend_from_slice(&20_u16.to_le_bytes());
        entry.describe(&mut out)?;
        // No comment, the first part, no attributes inside or outside.
        out.extend_from_slice(&[0; 10]);
        out.extend_from_slice(&start.to_le_bytes());
        out.extend_from_slice(entry.name.as_bytes());
    }
    let size = length(out.len())? - directory;
    out.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&directory.to_le_bytes());
    out.extend_from_slice(&0_u16.to_le_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_time_of_a_file_from_1980_to_2099() {
        // What `fflate` writes for the same moments with its clock in UTC.
        assert_eq!(time_of(Moment(315_532_800_000)).ok(), Some(2_162_688), "1980-01-01 00:00:00");
        assert_eq!(time_of(Moment(4_102_444_799_999)).ok(), Some(4_020_223_869), "2099-12-31 23:59:59");
        assert_eq!(time_of(Moment(1_798_124_645_678)).ok(), Some(1_570_273_410), "2026-12-24 15:04:05");
        for outside in [315_532_799_999, 4_102_444_800_000, 0, -1, i64::MIN, i64::MAX] {
            let refused = time_of(Moment(outside)).err().map(|error| error.to_string());
            assert_eq!(refused.as_deref(), Some("date not in range 1980-2099"), "{outside}");
        }
    }
}
