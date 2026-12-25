//! The text of a session as a document of Yjs, with `yrs`. Every document here counts in
//! UTF-16 units, as the browser does: [`doc`] is the only place that makes one.

use yrs::updates::decoder::Decode as _;
use yrs::{
    ClientID, Doc, GetString as _, IdSet, OffsetKind, Options, ReadTxn as _, StateVector, Text as _, TextRef, Transact as _, Update,
};

use super::wire::{Broken, Reader, put_length, put_uint};
use crate::errors::{Error, Result};

/// The name of the one shared text of a document: `doc.getText("text")`.
pub const TEXT: &str = "text";

/// The largest number of a client that a document holds: `Number.MAX_SAFE_INTEGER`.
const MOST_CLIENT: u64 = (1 << 53) - 1;

/// A document as the browser's, under a client number. The default of `yrs` counts an index
/// in bytes of UTF-8, which puts every edit after the first accent in the wrong place: with
/// it, `rewrite` gave the text of `yjs` for 18 of 80 pairs and panicked for 18.
///
/// ```
/// use lonely_wiki_server::together::text::{doc, string, text};
/// use yrs::{Text as _, Transact as _};
///
/// let document = doc(7);
/// let words = text(&document);
/// words.insert(&mut document.transact_mut(), 0, "ação 😀");
/// // Seven units, as `"ação 😀".length` in the browser, and not the eleven bytes.
/// assert_eq!(words.len(&document.transact()), 7);
/// assert_eq!(string(&document), "ação 😀");
/// ```
#[must_use]
pub fn doc(client: u64) -> Doc {
    let mut options = Options::with_client_id(ClientID::new(client & MOST_CLIENT));
    options.offset_kind = OffsetKind::Utf16;
    Doc::with_options(options)
}

/// The text of a document.
#[must_use]
pub fn text(document: &Doc) -> TextRef {
    document.get_or_insert_text(TEXT)
}

/// What the text of a document says.
#[must_use]
pub fn string(document: &Doc) -> String {
    let words = text(document);
    words.get_string(&document.transact())
}

/// The text of a revision as a document of Yjs, always the same bytes for the same revision:
/// `seeded` of `together.ts`. So a browser that comes back with a text that started from this
/// revision joins a session that started from it too, and the page is not written twice.
///
/// ```
/// use lonely_wiki_server::together::text::seeded;
///
/// // What `seeded(41, "Olá")` of the TypeScript writes: one piece of text, by the client 41.
/// assert_eq!(seeded(41, "Olá"), [1, 1, 41, 0, 4, 1, 4, b't', b'e', b'x', b't', 4, b'O', b'l', 0xc3, 0xa1, 0]);
/// assert_eq!(seeded(41, ""), [0, 0]);
/// ```
#[must_use]
pub fn seeded(revision: u64, content: &str) -> Vec<u8> {
    let document = doc(revision);
    let words = text(&document);
    if !content.is_empty() {
        words.insert(&mut document.transact_mut(), 0, content);
    }
    state(&document)
}

/// The whole document as one update: `Y.encodeStateAsUpdate(doc)`, without the updates that
/// wait for others.
///
/// `yjs` adds what waits to the update, and `yrs` does so too in `encode_state_as_update_v1`,
/// where it panics when what waits is not written back as it was read: three bytes from a
/// browser were enough, and every answer to a new browser panicked after them. What waits is
/// given to nobody here. A browser gets it when it goes in, with the update that the document
/// emits then.
#[must_use]
pub fn state(document: &Doc) -> Vec<u8> {
    lacking(document, &StateVector::default())
}

/// What a document has past a state vector, with its deletions in the order of `yjs`.
fn lacking(document: &Doc, held: &StateVector) -> Vec<u8> {
    let txn = document.transact();
    in_order(txn.encode_diff_v1(held), &txn.snapshot().delete_set)
}

/// An update with the deletions at its end in the order in which `yjs` writes them: the
/// clients from the largest number to the smallest. `yrs` writes them from the smallest to
/// the largest, which says the same and is other bytes. With this the answer to a new browser
/// and what everyone is sent are the bytes that the Node server sends.
///
/// `deleted` is what the update says was deleted. An update that does not end with it, as
/// `yrs` writes it, is left as it is.
#[must_use]
pub fn in_order(mut update: Vec<u8>, deleted: &IdSet) -> Vec<u8> {
    let clients: Vec<(u64, Vec<(u32, u32)>)> = deleted
        .iter()
        .map(|(client, ranges)| (client.get(), ranges.iter().map(|range| (range.start, range.end.saturating_sub(range.start))).collect()))
        .collect();
    if clients.len() < 2 {
        return update;
    }
    let written = |clients: &mut dyn Iterator<Item = &(u64, Vec<(u32, u32)>)>| {
        let mut out = Vec::new();
        put_length(&mut out, deleted.len());
        for (client, ranges) in clients {
            #[allow(clippy::cast_precision_loss, reason = "the largest client is 2^53 - 1")]
            put_uint(&mut out, *client as f64);
            put_length(&mut out, ranges.len());
            for (clock, length) in ranges {
                put_uint(&mut out, f64::from(*clock));
                put_uint(&mut out, f64::from(*length));
            }
        }
        out
    };
    let theirs = written(&mut clients.iter());
    if update.ends_with(&theirs) {
        update.truncate(update.len() - theirs.len());
        update.extend(written(&mut clients.iter().rev()));
    }
    update
}

/// The state vector of a document as the wire carries it: `Y.encodeStateVector(doc)`, which
/// writes the clients from the largest number to the smallest.
#[must_use]
pub fn vector(document: &Doc) -> Vec<u8> {
    let held = document.transact().state_vector();
    let mut clients: Vec<(u64, u32)> = held.iter().map(|(client, clock)| (client.get(), *clock)).collect();
    clients.sort_unstable_by_key(|one| std::cmp::Reverse(one.0));
    let mut out = Vec::with_capacity(1 + clients.len() * 8);
    put_length(&mut out, clients.len());
    for (client, clock) in clients {
        #[allow(clippy::cast_precision_loss, reason = "the largest client is 2^53 - 1")]
        put_uint(&mut out, client as f64);
        put_uint(&mut out, f64::from(clock));
    }
    out
}

/// A state vector as `Y.decodeStateVector` reads it: each client and how many units of it are
/// known. A client that comes twice has its last clock.
///
/// # Errors
/// What `lib0` throws when the bytes end early or a number is out of range.
pub fn clocks(vector: &[u8]) -> std::result::Result<Vec<(f64, f64)>, Broken> {
    let mut reader = Reader::new(vector);
    let mut clocks: Vec<(f64, f64)> = Vec::new();
    let mut left = reader.uint()?;
    while left > 0.0 {
        let (client, clock) = (reader.uint()?, reader.uint()?);
        #[allow(clippy::float_cmp, reason = "the numbers are whole, and JavaScript compares them so")]
        match clocks.iter_mut().find(|(one, _)| *one == client || (one.is_nan() && client.is_nan())) {
            Some(entry) => entry.1 = clock,
            None => clocks.push((client, clock)),
        }
        left -= 1.0;
    }
    Ok(clocks)
}

/// How many units of a client a document has: `Y.getState`. A number that no document holds
/// as a client has none.
#[must_use]
pub fn known(document: &Doc, client: f64) -> f64 {
    #[allow(clippy::cast_precision_loss, reason = "the largest client is 2^53 - 1")]
    let whole = client.fract() == 0.0 && (0.0..=MOST_CLIENT as f64).contains(&client);
    if !whole {
        return 0.0;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number from 0 to 2^53 - 1")]
    let client = ClientID::new(client as u64);
    f64::from(document.transact().state_vector().get(&client))
}

/// What a document has that a state vector lacks, as one update:
/// `Y.encodeStateAsUpdate(doc, vector)`.
///
/// # Errors
/// What `lib0` throws when the vector is not one.
pub fn diff(document: &Doc, vector: &[u8]) -> std::result::Result<Vec<u8>, Broken> {
    let mut held = StateVector::default();
    for (client, clock) in clocks(vector)? {
        // A client that no document holds changes nothing, and a clock past what a document
        // counts has everything.
        #[allow(clippy::cast_precision_loss, reason = "the largest client is 2^53 - 1")]
        let whole = client.fract() == 0.0 && (0.0..=MOST_CLIENT as f64).contains(&client);
        if !whole {
            continue;
        }
        // `getState(store, client) > clock` is false for a clock that is not a number: who
        // sends one has everything of that client.
        let clock = if clock.is_nan() { f64::from(u32::MAX) } else { clock.min(f64::from(u32::MAX)) };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number, cut to what a clock holds")]
        let (client, clock) = (ClientID::new(client as u64), clock as u32);
        // `clocks` kept the last clock of a client that came twice, as `Map.set` does.
        held.set_max(client, clock);
    }
    Ok(lacking(document, &held))
}

/// Apply an update of the wire: `Y.applyUpdate(doc, update)`.
///
/// # Errors
/// When the bytes are not an update, in the words of `yrs`.
pub fn apply(document: &Doc, update: &[u8]) -> std::result::Result<(), String> {
    let update = Update::decode_v1(update).map_err(|error| error.to_string())?;
    document.transact_mut().apply_update(update).map_err(|error| error.to_string())
}

/// Whether a document holds updates that wait for others: an update came whose beginning did
/// not. Its text then lacks words that a browser has.
#[must_use]
pub fn waits(document: &Doc) -> bool {
    document.transact().has_missing_updates()
}

/// Give a document once more what it holds waiting. `yrs` looks at what waits only when an
/// update of the client that it waits for comes in, and some orders of the same updates leave
/// it waiting for what it already has: 12 of 1,352 orders tried, where `yjs` had the whole
/// text. Reading its own state once more made each of them whole.
pub fn settle(document: &Doc) {
    if !waits(document) {
        return;
    }
    // The state with what waits is the one call of `yrs` that panics on what a browser sent.
    let whole =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| document.transact().encode_state_as_update_v1(&StateVector::default())));
    if let Ok(whole) = whole {
        let _ = guarded(|| apply(document, &whole));
    }
}

/// Run a piece of work that hands `yrs` the bytes of a browser. `yrs` 0.28 panics on some
/// updates that are not what `yjs` writes, where `yjs` throws an error or reads nonsense: a
/// client number past 2^53, a length that passes 2^32, a piece that names a place inside
/// another. A panic is an error here, for the caller to close the one connection that sent
/// the bytes.
///
/// # Errors
/// When the work panicked.
pub fn guarded<T>(work: impl FnOnce() -> T) -> std::result::Result<T, Broken> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).map_err(|_| Broken("The document did not take the bytes"))
}

/// Make a text say `to` where it says `from`, changing only what differs between the two:
/// `rewrite` of `together.ts`. The places are counted in UTF-16 units, and a character of two
/// units is changed whole.
///
/// `yrs` panics on a deletion that runs past the end of a text, where `yjs` throws an error,
/// so the place is checked first.
///
/// ```
/// use lonely_wiki_server::together::text::{apply, doc, rewrite, seeded, string, text};
///
/// let document = doc(7);
/// apply(&document, &seeded(3, "a😀b")).unwrap();
/// rewrite(&document, &text(&document), "a😀b", "a😁b").unwrap();
/// assert_eq!(string(&document), "a😁b");
/// // A text that does not say `from` is not touched.
/// assert!(rewrite(&document, &text(&document), "a long text that is not there", "x").is_err());
/// ```
///
/// # Errors
/// When the text is shorter than `from` says.
pub fn rewrite(document: &Doc, words: &TextRef, from: &str, to: &str) -> Result<()> {
    let from: Vec<u16> = from.encode_utf16().collect();
    let to: Vec<u16> = to.encode_utf16().collect();
    let mut start = 0;
    while start < from.len() && start < to.len() && from[start] == to[start] {
        start += 1;
    }
    let (mut end_from, mut end_to) = (from.len(), to.len());
    while end_from > start && end_to > start && from[end_from - 1] == to[end_to - 1] {
        end_from -= 1;
        end_to -= 1;
    }
    // A character of two units is changed whole.
    let high = |unit: Option<&u16>| unit.is_some_and(|unit| (0xd800..=0xdbff).contains(unit));
    if start > 0 && high(from.get(start - 1)) {
        start -= 1;
    }
    if end_from > 0 && high(from.get(end_from - 1)) && end_from < from.len() {
        end_from += 1;
        end_to += 1;
    }
    let outside = || Error::internal("A text of a session is shorter than the text that was saved from it.");
    let (at, length) = (u32::try_from(start).map_err(|_| outside())?, u32::try_from(end_from - start).map_err(|_| outside())?);
    let mut txn = document.transact_mut();
    if u64::from(at) + u64::from(length) > u64::from(words.len(&txn)) || end_to > to.len() {
        return Err(outside());
    }
    if length > 0 {
        words.remove_range(&mut txn, at, length);
    }
    let piece = String::from_utf16_lossy(&to[start..end_to]);
    if !piece.is_empty() {
        words.insert(&mut txn, at, &piece);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_state_vector_as_yjs_does() {
        let document = doc(9);
        assert!(apply(&document, &seeded(41, "Olá")).is_ok());
        assert_eq!(clocks(&vector(&document)), Ok(vec![(41.0, 3.0)]));
        assert_eq!(clocks(&[2, 5, 1, 5, 7]), Ok(vec![(5.0, 7.0)]));
        assert_eq!(clocks(&[0]), Ok(Vec::new()));
        assert_eq!(clocks(&[0, 9, 9]), Ok(Vec::new()));
        assert!(clocks(&[]).is_err());
        assert!(clocks(&[5, 1]).is_err());
        assert_eq!(known(&document, 41.0), 3.0);
        assert_eq!(known(&document, 42.0), 0.0);
        assert_eq!(known(&document, 1e300), 0.0);
        assert_eq!(known(&document, f64::NAN), 0.0);
    }

    #[test]
    fn gives_what_a_state_vector_lacks() {
        let document = doc(9);
        assert!(apply(&document, &seeded(41, "Olá")).is_ok());
        let whole = state(&document);
        assert_eq!(diff(&document, &[0]), Ok(whole.clone()));
        // Who has all of it gets an update that says nothing.
        assert_eq!(diff(&document, &vector(&document)), Ok(vec![0, 0]));
        // A client that no document holds, and one that comes twice.
        let mut odd = vec![3];
        odd.extend([255, 255, 255, 255, 255, 255, 255, 0x7f, 1]);
        odd.extend([41, 3, 41, 0]);
        assert_eq!(diff(&document, &odd), Ok(whole));
        assert!(diff(&document, &[5, 1]).is_err());
    }

    #[test]
    fn says_when_an_update_waits_for_another() {
        let writer = doc(777);
        let words = text(&writer);
        words.insert(&mut writer.transact_mut(), 0, "one ");
        let first = state(&writer);
        let before = vector(&writer);
        words.insert(&mut writer.transact_mut(), 4, "two ");
        let second = diff(&writer, &before).unwrap_or_default();
        let room = doc(1);
        assert!(apply(&room, &second).is_ok());
        assert!(waits(&room));
        assert_eq!(string(&room), "");
        assert!(apply(&room, &first).is_ok());
        assert!(!waits(&room));
        assert_eq!(string(&room), "one two ");
    }

    #[test]
    fn does_not_delete_past_the_end_of_a_text() {
        let document = doc(7);
        assert!(apply(&document, &seeded(3, "abc")).is_ok());
        let words = text(&document);
        let refused = rewrite(&document, &words, "abcdefgh", "abc");
        assert!(refused.is_err());
        assert_eq!(string(&document), "abc");
        assert!(rewrite(&document, &words, "abc", "").is_ok());
        assert_eq!(string(&document), "");
        assert!(rewrite(&document, &words, "", "😀").is_ok());
        assert_eq!(string(&document), "😀");
    }
}
