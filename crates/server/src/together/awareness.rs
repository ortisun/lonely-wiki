//! Who is in a session and where each cursor is: the `Awareness` of `y-protocols`, written by
//! its rules. Each browser says its own state under the number of its document, with a clock
//! that it raises each time, and the wiki sends the state on to everyone.
//!
//! `yrs::sync::Awareness` is not used. It raises the clock of a state that it removes, so a
//! browser that comes back with the clock it had is not shown, and it has no timer: a cursor
//! of `y-protocols` that is not renewed for 30 seconds is removed, checked every 3 seconds.
//!
//! The wiki is in no session, so it has no state of its own. It still has a number, as the
//! document of the room has, and `y-protocols` treats a state under that number as the wiki's
//! own: it renews it and never lets it lapse. A browser could only use that number by drawing
//! it, one chance in 2^32, and it is kept as the Node server has it.

use super::json::{Js, stringify};
use super::wire::{Broken, put_buffer, put_length, put_uint};

/// How long a state lives without being renewed: `outdatedTimeout` of `y-protocols`.
pub const OUTDATED: i64 = 30_000;
/// How often the states are looked at: a tenth of [`OUTDATED`].
pub const CHECK_EVERY: i64 = 3000;

/// One entry of an update: the number of a browser's document, its clock, and its state.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The number under which the cursor is shown.
    pub client: f64,
    /// How many times the state was said.
    pub clock: f64,
    /// The state, or `null` for a cursor that is gone.
    pub state: Js,
}

/// A state as it is sent on: what `JSON.stringify` writes of it.
#[derive(Debug, Clone)]
struct State {
    written: String,
    /// Whether JavaScript takes it for false, and so sends `null` in its place.
    falsy: bool,
}

#[derive(Debug, Clone, Copy)]
struct Meta {
    clock: f64,
    updated: i64,
}

/// Two numbers that are the same key of a `Map` of JavaScript, where `NaN` is itself.
#[must_use]
pub fn same(one: f64, other: f64) -> bool {
    #[allow(clippy::float_cmp, reason = "the numbers are whole, and JavaScript compares them so")]
    let equal = one == other;
    equal || (one.is_nan() && other.is_nan())
}

/// The states of one session.
#[derive(Debug)]
pub struct Awareness {
    /// The number of the wiki's own document.
    own: f64,
    /// The states, in the order in which each client got one: `awareness.states`.
    states: Vec<(f64, State)>,
    /// The clock of every client that was ever seen, in that order: `awareness.meta`.
    meta: Vec<(f64, Meta)>,
}

impl Awareness {
    /// The states of a new session. The wiki sets its own state and takes it away, as
    /// `new Awareness(doc)` and `setLocalState(null)` do, which leaves its clock at 1.
    #[must_use]
    pub fn new(own: u32, now: i64) -> Self {
        Self { own: f64::from(own), states: Vec::new(), meta: vec![(f64::from(own), Meta { clock: 1.0, updated: now })] }
    }

    fn state(&self, client: f64) -> Option<&State> {
        self.states.iter().find(|(one, _)| same(*one, client)).map(|(_, state)| state)
    }

    fn meta(&self, client: f64) -> Option<Meta> {
        self.meta.iter().find(|(one, _)| same(*one, client)).map(|(_, meta)| *meta)
    }

    fn set_meta(&mut self, client: f64, meta: Meta) {
        match self.meta.iter_mut().find(|(one, _)| same(*one, client)) {
            Some(entry) => entry.1 = meta,
            None => self.meta.push((client, meta)),
        }
    }

    fn delete(&mut self, client: f64) {
        self.states.retain(|(one, _)| !same(*one, client));
    }

    /// Whether the wiki's own number has a state that JavaScript takes for true:
    /// `getLocalState() !== null`.
    fn local(&self) -> bool {
        self.state(self.own).is_some_and(|state| !state.falsy)
    }

    /// The clients that have a state, in the order in which each got it.
    #[must_use]
    pub fn here(&self) -> Vec<f64> {
        self.states.iter().map(|(client, _)| *client).collect()
    }

    /// How many states and how many clocks the session keeps, for the measurements.
    #[must_use]
    pub fn sizes(&self) -> (usize, usize) {
        (self.states.len(), self.meta.len())
    }

    /// `applyAwarenessUpdate`: takes the entries that are newer than what is known, and
    /// answers the clients whose state changed, the added first, then the changed, then the
    /// removed. Everyone in the session is sent those.
    pub fn apply(&mut self, entries: &[Entry], now: i64) -> Vec<f64> {
        let (mut added, mut updated, mut removed) = (Vec::new(), Vec::new(), Vec::new());
        for Entry { client, clock, state } in entries {
            let (client, mut clock) = (*client, *clock);
            let known = self.meta(client);
            let current = known.map_or(0.0, |meta| meta.clock);
            let gone = matches!(state, Js::Null);
            #[allow(clippy::float_cmp, reason = "clocks are whole numbers, compared as JavaScript does")]
            let newer = current < clock || (current == clock && gone && self.state(client).is_some());
            if !newer {
                continue;
            }
            if gone {
                // Nobody else takes away the state under the wiki's own number.
                if same(client, self.own) && self.local() {
                    clock += 1.0;
                } else {
                    self.delete(client);
                }
            } else {
                let kept = State { written: stringify(state), falsy: state.falsy() };
                match self.states.iter_mut().find(|(one, _)| same(*one, client)) {
                    Some(entry) => entry.1 = kept,
                    None => self.states.push((client, kept)),
                }
            }
            self.set_meta(client, Meta { clock, updated: now });
            if known.is_none() && !gone {
                added.push(client);
            } else if known.is_some() && gone {
                removed.push(client);
            } else if !gone {
                updated.push(client);
            }
        }
        added.extend(updated);
        added.extend(removed);
        added
    }

    /// `removeAwarenessStates`: the states of a connection that closed, or that nobody
    /// renewed. Answers the clients that had a state, for everyone to be told.
    pub fn remove(&mut self, clients: &[f64], now: i64) -> Vec<f64> {
        let mut removed = Vec::new();
        for client in clients {
            if self.state(*client).is_none() {
                continue;
            }
            self.delete(*client);
            if same(*client, self.own)
                && let Some(meta) = self.meta(*client)
            {
                self.set_meta(*client, Meta { clock: meta.clock + 1.0, updated: now });
            }
            removed.push(*client);
        }
        removed
    }

    /// What the timer of `y-protocols` does every [`CHECK_EVERY`] milliseconds: a state under
    /// the wiki's own number is renewed after half of [`OUTDATED`], and a state that nobody
    /// renewed for all of it is removed. Answers what everyone is told, one list for each
    /// message.
    pub fn check(&mut self, now: i64) -> Vec<Vec<f64>> {
        let mut told = Vec::new();
        if self.local()
            && let Some(meta) = self.meta(self.own)
            && OUTDATED / 2 <= now - meta.updated
        {
            self.set_meta(self.own, Meta { clock: meta.clock + 1.0, updated: now });
            told.push(vec![self.own]);
        }
        let old: Vec<f64> = self
            .meta
            .iter()
            .filter(|(client, meta)| !same(*client, self.own) && OUTDATED <= now - meta.updated && self.state(*client).is_some())
            .map(|(client, _)| *client)
            .collect();
        let removed = self.remove(&old, now);
        if !removed.is_empty() {
            told.push(removed);
        }
        told
    }

    /// `encodeAwarenessUpdate`: the state and the clock of some clients, as the wire carries
    /// them. A client without a state, or with one that JavaScript takes for false, is `null`.
    #[must_use]
    pub fn encode(&self, clients: &[f64]) -> Vec<u8> {
        let mut out = Vec::new();
        put_length(&mut out, clients.len());
        for client in clients {
            let state = self.state(*client).filter(|state| !state.falsy).map_or("null", |state| state.written.as_str());
            put_uint(&mut out, *client);
            put_uint(&mut out, self.meta(*client).map_or(0.0, |meta| meta.clock));
            put_buffer(&mut out, state.as_bytes());
        }
        out
    }
}

/// The entries of an update, read one at a time: each is given to `each` before the next is
/// read, as `honest` of `together.ts` looks at each state before it reads the next.
///
/// # Errors
/// What `lib0` and `JSON.parse` throw for the update, and what `each` answers.
pub fn entries(update: &[u8], mut each: impl FnMut(&Entry) -> Result<bool, Broken>) -> Result<Option<Vec<Entry>>, Broken> {
    let mut reader = super::wire::Reader::new(update);
    let mut left = reader.uint()?;
    let mut read = Vec::new();
    // `for (let left = readVarUint(decoder); left > 0; left -= 1)`: a count that is not a
    // number reads nothing.
    while left > 0.0 {
        let client = reader.uint()?;
        let clock = reader.uint()?;
        let state = super::json::parse(reader.string()?)?;
        let entry = Entry { client, clock, state };
        if !each(&entry)? {
            return Ok(None);
        }
        read.push(entry);
        left -= 1.0;
    }
    Ok(Some(read))
}

#[cfg(test)]
mod tests {
    use super::super::json::parse;
    use super::*;

    fn entry(client: f64, clock: f64, state: &str) -> Entry {
        Entry { client, clock, state: parse(state).unwrap_or(Js::Null) }
    }

    /// An update as lines: `client clock state`.
    fn said(awareness: &Awareness, clients: &[f64]) -> Vec<String> {
        let update = awareness.encode(clients);
        let mut lines = Vec::new();
        let read = entries(&update, |entry| {
            lines.push(format!("{} {} {}", entry.client, entry.clock, stringify(&entry.state)));
            Ok(true)
        });
        assert!(read.is_ok());
        lines
    }

    #[test]
    fn shows_a_cursor_that_comes_back_with_the_next_clock() {
        let mut awareness = Awareness::new(900, 0);
        let eva = r#"{"user":{"name":"Eva"}}"#;
        assert_eq!(awareness.apply(&[entry(111.0, 4.0, eva)], 0), [111.0]);
        // The connection closes: the cursor goes, and its clock stays at 4.
        assert_eq!(awareness.remove(&[111.0], 10), [111.0]);
        assert_eq!(said(&awareness, &[111.0]), ["111 4 null"]);
        assert!(awareness.here().is_empty());
        // The same clock says nothing new, and the next one shows the cursor again.
        assert!(awareness.apply(&[entry(111.0, 4.0, eva)], 20).is_empty());
        assert_eq!(awareness.apply(&[entry(111.0, 5.0, eva)], 20), [111.0]);
        assert_eq!(said(&awareness, &[111.0]), [format!("111 5 {eva}")]);
    }

    #[test]
    fn takes_only_what_is_newer() {
        let mut awareness = Awareness::new(900, 0);
        // The clock 0 is not newer than a client that was never seen.
        assert!(awareness.apply(&[entry(111.0, 0.0, "{}")], 0).is_empty());
        assert_eq!(awareness.apply(&[entry(111.0, 3.0, r#"{"n":1}"#)], 0), [111.0]);
        assert!(awareness.apply(&[entry(111.0, 3.0, r#"{"n":2}"#)], 0).is_empty());
        assert_eq!(said(&awareness, &[111.0]), [r#"111 3 {"n":1}"#]);
        // A removal with the same clock is taken, once.
        assert_eq!(awareness.apply(&[entry(111.0, 3.0, "null")], 0), [111.0]);
        assert!(awareness.apply(&[entry(111.0, 3.0, "null")], 0).is_empty());
        // A removal of a cursor that was never there says nothing, and its clock is kept.
        assert!(awareness.apply(&[entry(222.0, 3.0, "null")], 0).is_empty());
        assert!(awareness.apply(&[entry(222.0, 3.0, "{}")], 0).is_empty());
        assert_eq!(awareness.apply(&[entry(222.0, 4.0, "{}")], 0), [222.0]);
        // The added come first, then the changed, then the removed.
        let told = awareness.apply(&[entry(222.0, 5.0, "null"), entry(111.0, 9.0, "{}"), entry(333.0, 1.0, "{}")], 0);
        assert_eq!(told, [333.0, 111.0, 222.0]);
        assert_eq!(awareness.here(), [111.0, 333.0]);
    }

    #[test]
    fn sends_a_state_that_javascript_takes_for_false_as_null() {
        let mut awareness = Awareness::new(900, 0);
        assert_eq!(
            awareness.apply(&[entry(111.0, 1.0, "0"), entry(112.0, 1.0, "\"\""), entry(113.0, 1.0, "[]")], 0),
            [111.0, 112.0, 113.0]
        );
        assert_eq!(said(&awareness, &[111.0, 112.0, 113.0]), ["111 1 null", "112 1 null", "113 1 []"]);
        // It is still a state: the client is listed, and is removed when its connection closes.
        assert_eq!(awareness.here(), [111.0, 112.0, 113.0]);
        assert_eq!(awareness.remove(&[112.0, 999.0, 111.0], 0), [112.0, 111.0]);
    }

    #[test]
    fn removes_a_cursor_that_nobody_renewed_for_thirty_seconds() {
        let mut awareness = Awareness::new(900, 0);
        awareness.apply(&[entry(111.0, 1.0, "{}")], 1000);
        awareness.apply(&[entry(222.0, 1.0, "{}")], 2000);
        assert!(awareness.check(30_999).is_empty());
        assert_eq!(awareness.check(31_000), [vec![111.0]]);
        // Renewed in time, the other stays.
        awareness.apply(&[entry(222.0, 2.0, "{}")], 31_500);
        assert!(awareness.check(61_499).is_empty());
        assert_eq!(awareness.check(61_500), [vec![222.0]]);
        assert!(awareness.check(1_000_000).is_empty());
    }

    #[test]
    fn keeps_a_state_under_its_own_number_as_y_protocols_does() {
        let mut awareness = Awareness::new(900, 0);
        // The wiki said its own state and took it away: only a clock past 1 is newer.
        assert!(awareness.apply(&[entry(900.0, 1.0, "{}")], 0).is_empty());
        assert_eq!(awareness.apply(&[entry(900.0, 2.0, r#"{"a":1}"#)], 0), [900.0]);
        // It is renewed after fifteen seconds, and never lapses.
        assert!(awareness.check(14_999).is_empty());
        assert_eq!(awareness.check(15_000), [vec![900.0]]);
        assert_eq!(said(&awareness, &[900.0]), [r#"900 3 {"a":1}"#]);
        assert_eq!(awareness.check(60_000), [vec![900.0]]);
        // Someone else says that it is gone: the clock goes up, and the state stays.
        assert_eq!(awareness.apply(&[entry(900.0, 9.0, "null")], 60_000), [900.0]);
        assert_eq!(said(&awareness, &[900.0]), [r#"900 10 {"a":1}"#]);
        // The connection that said it closes: then it goes, and its clock goes up once more.
        assert_eq!(awareness.remove(&[900.0], 60_000), [900.0]);
        assert_eq!(said(&awareness, &[900.0]), ["900 11 null"]);
    }

    #[test]
    fn reads_an_update_one_entry_at_a_time() {
        let mut awareness = Awareness::new(900, 0);
        awareness.apply(&[entry(111.0, 1.0, r#"{"user":{"name":"Eva"}}"#), entry(f64::NAN, 2.0, "{}")], 0);
        // A client that is not a number is one client, written as 0.
        let update = awareness.encode(&[111.0, f64::NAN]);
        let mut seen = Vec::new();
        let read = entries(&update, |entry| {
            seen.push(entry.client);
            Ok(true)
        });
        assert_eq!(seen, [111.0, 0.0]);
        assert_eq!(read.map(|list| list.map(|list| list.len())), Ok(Some(2)));
        // The first entry is looked at before the second is read, and a refusal stops the reading.
        let mut broken = update.clone();
        broken.truncate(update.len() - 1);
        let mut looked = 0;
        let read = entries(&broken, |_| {
            looked += 1;
            Ok(true)
        });
        assert_eq!((looked, read.is_err()), (1, true));
        assert_eq!(entries(&update, |_| Ok(false)), Ok(None));
        assert_eq!(entries(&[], |_| Ok(true)), Err(Broken("Unexpected end of array")));
    }
}
