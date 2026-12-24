//! What the interpreter answered, kept so that it is asked once for each text. A cache is
//! bounded in bytes: when it is full, what was read longest ago leaves first.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use sha2::{Digest, Sha256};

use super::Problem;

/// The name of an answer: the fingerprint of what was asked. The text of a block of code is
/// not kept a second time only to find its colors again.
pub(super) type Key = [u8; 32];

/// The key of some parts. Each part is written with its length, so that two different
/// questions never make the same bytes.
pub(super) fn key(parts: &[&[u8]]) -> Key {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    hash.finalize().into()
}

/// What an entry costs beyond its answer: its key, its fields, and its place in the order.
const OVERHEAD: usize = 160;

/// How many bytes an answer holds.
pub(super) trait Weigh {
    /// The bytes of the answer, without what the cache adds.
    fn weight(&self) -> usize;
}

impl Weigh for String {
    fn weight(&self) -> usize {
        self.len()
    }
}

impl Weigh for Option<Problem> {
    fn weight(&self) -> usize {
        self.as_ref().map_or(0, |problem| problem.message.len() + problem.code.as_ref().map_or(0, String::len))
    }
}

struct Entry<V> {
    value: V,
    bytes: usize,
    /// When it was last read, as a count. Its newest record in `order` has the same count.
    stamp: u64,
    /// When the answer stops being true, for one that was made because a limit was hit.
    until: Option<Instant>,
}

struct Kept<V> {
    entries: HashMap<Key, Entry<V>>,
    /// The keys in the order they were read. A key is written again at each read, so only the
    /// record whose count is the count of the entry stands for it.
    order: VecDeque<(Key, u64)>,
    bytes: usize,
    count: u64,
}

/// The answers to one kind of question.
pub(super) struct Cache<V> {
    kept: Mutex<Kept<V>>,
    most: usize,
}

impl<V: Clone + Weigh> Cache<V> {
    /// A cache that holds `most` bytes at most.
    pub(super) fn new(most: usize) -> Self {
        Self { kept: Mutex::new(Kept { entries: HashMap::new(), order: VecDeque::new(), bytes: 0, count: 0 }), most }
    }

    /// The answer that was kept for a key, unless its time has passed.
    pub(super) fn get(&self, key: &Key, now: Instant) -> Option<V> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = &mut *kept;
        let passed = kept.entries.get(key)?.until.is_some_and(|until| now >= until);
        if passed {
            if let Some(entry) = kept.entries.remove(key) {
                kept.bytes -= entry.bytes;
            }
            return None;
        }
        kept.count += 1;
        let entry = kept.entries.get_mut(key)?;
        entry.stamp = kept.count;
        kept.order.push_back((*key, kept.count));
        let value = entry.value.clone();
        // The order holds one record for each read. When it has grown to several times the
        // entries, the records that no longer stand for an entry are dropped.
        if kept.order.len() > 4 * kept.entries.len() + 64 {
            let entries = &kept.entries;
            kept.order.retain(|(key, stamp)| entries.get(key).is_some_and(|entry| entry.stamp == *stamp));
        }
        Some(value)
    }

    /// Keeps an answer, until `until` when that is given. An answer larger than a quarter of
    /// the cache is not kept: it would push out everything else.
    pub(super) fn put(&self, key: Key, value: V, until: Option<Instant>) {
        let bytes = value.weight() + OVERHEAD;
        if bytes > self.most / 4 {
            return;
        }
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = &mut *kept;
        kept.count += 1;
        if let Some(old) = kept.entries.insert(key, Entry { value, bytes, stamp: kept.count, until }) {
            kept.bytes -= old.bytes;
        }
        kept.bytes += bytes;
        kept.order.push_back((key, kept.count));
        while kept.bytes > self.most {
            let Some((oldest, stamp)) = kept.order.pop_front() else { break };
            if kept.entries.get(&oldest).is_some_and(|entry| entry.stamp == stamp)
                && let Some(entry) = kept.entries.remove(&oldest)
            {
                kept.bytes -= entry.bytes;
            }
        }
    }

    /// How many bytes the cache holds now, and how many answers.
    #[cfg(test)]
    pub(super) fn size(&self) -> (usize, usize) {
        let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        (kept.bytes, kept.entries.len())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn named(number: usize) -> Key {
        key(&[number.to_string().as_bytes()])
    }

    #[test]
    fn makes_a_different_key_for_parts_that_join_into_the_same_text() {
        assert_ne!(key(&[b"ab", b"c"]), key(&[b"a", b"bc"]));
        assert_ne!(key(&[b"", b"abc"]), key(&[b"abc", b""]));
        assert_eq!(key(&[b"ab", b"c"]), key(&[b"ab", b"c"]));
    }

    #[test]
    fn stays_within_its_bytes_and_drops_what_was_read_longest_ago() {
        let cache = Cache::<String>::new(10_000);
        let now = Instant::now();
        for number in 0..200 {
            cache.put(named(number), "x".repeat(840), None);
            // The first answer is read at every turn, so it is never the oldest.
            assert_eq!(cache.get(&named(0), now).map(|text| text.len()), Some(840));
            assert!(cache.size().0 <= 10_000, "{:?}", cache.size());
        }
        assert_eq!(cache.size(), (10_000, 10));
        assert!(cache.get(&named(1), now).is_none());
        assert!(cache.get(&named(190), now).is_none());
        assert!(cache.get(&named(199), now).is_some());
        // The record of the order does not grow with the reads.
        for _ in 0..10_000 {
            let _ = cache.get(&named(199), now);
        }
        let kept = cache.kept.lock().unwrap();
        assert!(kept.order.len() <= 4 * kept.entries.len() + 65, "{}", kept.order.len());
    }

    #[test]
    fn does_not_keep_an_answer_that_would_push_out_the_others() {
        let cache = Cache::<String>::new(10_000);
        cache.put(named(1), "x".repeat(2_500), None);
        assert_eq!(cache.size(), (0, 0));
        cache.put(named(1), "x".repeat(2_000), None);
        assert_eq!(cache.size(), (2_160, 1));
        // The same key again counts once.
        cache.put(named(1), "x".repeat(1_000), None);
        assert_eq!(cache.size(), (1_160, 1));
    }

    #[test]
    fn forgets_an_answer_when_its_time_has_passed() {
        let cache = Cache::<Option<Problem>>::new(10_000);
        let now = Instant::now();
        let problem = Some(Problem { code: None, message: "Too large.".to_owned() });
        cache.put(named(1), problem.clone(), Some(now + Duration::from_secs(60)));
        cache.put(named(2), None, None);
        assert_eq!(cache.get(&named(1), now + Duration::from_secs(59)), Some(problem));
        assert_eq!(cache.get(&named(1), now + Duration::from_secs(60)), None);
        assert_eq!(cache.get(&named(2), now + Duration::from_secs(3600)), Some(None));
        assert_eq!(cache.size(), (160, 1));
    }
}
