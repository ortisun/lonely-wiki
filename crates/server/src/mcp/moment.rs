//! `Date.parse` of the JavaScript that ran the Node server (V8), for `since` of the tool
//! `recent_changes`: the moment that a text names, in milliseconds since 1970, or nothing.
//!
//! An agent is asked for ISO 8601, and V8 reads much more: `Dec 23 2026`, `12/23/2026 6pm`,
//! `Wed, 23 Dec 2026 18:00:00 GMT`. This is the reader of V8 (`src/date/dateparser*`), step by
//! step, so that a text is the moment that it was for the Node server, or the same refusal.
//! `tests/mcp.rs` compares it with what Node answered for a few hundred texts.
//!
//! One thing is not the same. A moment written with a time and without a zone is in the zone
//! of the machine for JavaScript. Here it is in UTC, which is the zone of a container, as
//! `docs/server-in-rust.md` says of the export too.

/// "No value" of the composers of V8.
const NONE: i32 = i32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Word {
    /// A word that the reader does not know.
    Other,
    Month,
    Zone,
    /// `T`, between the day and the time of ISO 8601.
    Time,
    AmPm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    Invalid,
    Unknown,
    Space,
    /// A numeral: its value, of which only the first nine digits count, and how many
    /// characters it had.
    Number(i32, usize),
    Symbol(u8),
    End,
    /// A word: its kind, its value, and how many characters it had.
    Word(Word, i32, usize),
}

impl Token {
    fn is_symbol(self, symbol: u8) -> bool {
        self == Self::Symbol(symbol)
    }

    fn is_sign(self) -> bool {
        matches!(self, Self::Symbol(b'+' | b'-'))
    }

    fn is_z(self) -> bool {
        matches!(self, Self::Word(Word::Zone, 0, 1))
    }

    fn is_number(self) -> bool {
        matches!(self, Self::Number(..))
    }

    /// The value of a numeral with exactly this many characters.
    fn fixed(self, length: usize) -> Option<i32> {
        match self {
            Self::Number(value, had) if had == length => Some(value),
            _ => None,
        }
    }
}

/// The words that the reader knows, by their first three letters.
const WORDS: [(&[u8], Word, i32); 27] = [
    (b"jan", Word::Month, 1),
    (b"feb", Word::Month, 2),
    (b"mar", Word::Month, 3),
    (b"apr", Word::Month, 4),
    (b"may", Word::Month, 5),
    (b"jun", Word::Month, 6),
    (b"jul", Word::Month, 7),
    (b"aug", Word::Month, 8),
    (b"sep", Word::Month, 9),
    (b"oct", Word::Month, 10),
    (b"nov", Word::Month, 11),
    (b"dec", Word::Month, 12),
    (b"am", Word::AmPm, 0),
    (b"pm", Word::AmPm, 12),
    (b"ut", Word::Zone, 0),
    (b"utc", Word::Zone, 0),
    (b"z", Word::Zone, 0),
    (b"gmt", Word::Zone, 0),
    (b"cdt", Word::Zone, -5),
    (b"cst", Word::Zone, -6),
    (b"edt", Word::Zone, -4),
    (b"est", Word::Zone, -5),
    (b"mdt", Word::Zone, -6),
    (b"mst", Word::Zone, -7),
    (b"pdt", Word::Zone, -7),
    (b"pst", Word::Zone, -8),
    (b"t", Word::Time, 0),
];

/// What JavaScript counts as white space, without the ends of a line.
fn is_white(unit: u16) -> bool {
    matches!(unit, 0x09 | 0x0b | 0x0c | 0x20 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x202f | 0x205f | 0x3000 | 0xfeff)
}

fn is_line_end(unit: u16) -> bool {
    matches!(unit, 0x0a | 0x0d | 0x2028 | 0x2029)
}

/// The text, one unit of UTF-16 at a time, as V8 reads it. The unit after the end is 0.
struct Units {
    units: Vec<u16>,
    at: usize,
}

impl Units {
    fn now(&self) -> u16 {
        self.units.get(self.at).copied().unwrap_or(0)
    }

    fn skip(&mut self, unit: u8) -> bool {
        let found = self.now() == u16::from(unit);
        if found {
            self.at += 1;
        }
        found
    }

    fn scan(&mut self) -> Token {
        let start = self.at;
        let unit = self.now();
        if unit == 0 {
            return Token::End;
        }
        if (0x30..=0x39).contains(&unit) {
            let mut value: i32 = 0;
            let mut counted = 0;
            while self.now() == 0x30 {
                self.at += 1;
            }
            while (0x30..=0x39).contains(&self.now()) {
                if counted < 9 {
                    value = value * 10 + i32::from(self.now() - 0x30);
                }
                counted += 1;
                self.at += 1;
            }
            return Token::Number(value, self.at - start);
        }
        for symbol in *b":-+.)" {
            if self.skip(symbol) {
                return Token::Symbol(symbol);
            }
        }
        if unit >= 0x41 && !is_white(unit) {
            let mut first = [0_u16; 3];
            let mut length = 0;
            while self.now() >= 0x41 && !is_white(self.now()) {
                if length < 3 {
                    // The letters of ASCII in lower case, as V8 folds them.
                    first[length] = self.now() | 0x20;
                }
                length += 1;
                self.at += 1;
            }
            let known = WORDS.iter().find(|(word, kind, _)| {
                let same = (0..3).all(|place| first[place] == word.get(place).map_or(0, |letter| u16::from(*letter)));
                // Only the name of a month may be longer than its three letters.
                same && (length <= 3 || *kind == Word::Month)
            });
            return known.map_or(Token::Word(Word::Other, 0, length), |(_, kind, value)| Token::Word(*kind, *value, length));
        }
        if is_white(unit) || is_line_end(unit) {
            self.at += 1;
            return Token::Space;
        }
        if unit == 0x28 {
            // A comment in parentheses, which may hold others.
            let mut open = 0_i32;
            loop {
                match self.now() {
                    0x29 => open -= 1,
                    0x28 => open += 1,
                    _ => {}
                }
                self.at += 1;
                if open <= 0 || self.now() == 0 {
                    break;
                }
            }
            return Token::Unknown;
        }
        self.at += 1;
        Token::Unknown
    }
}

/// The tokens, with the next one read ahead.
struct Scanner {
    units: Units,
    next: Token,
}

impl Scanner {
    fn new(text: &str) -> Self {
        let mut units = Units { units: text.encode_utf16().collect(), at: 0 };
        let next = units.scan();
        Self { units, next }
    }

    fn take(&mut self) -> Token {
        std::mem::replace(&mut self.next, self.units.scan())
    }

    fn peek(&self) -> Token {
        self.next
    }

    fn skip(&mut self, symbol: u8) -> bool {
        let found = self.next.is_symbol(symbol);
        if found {
            self.next = self.units.scan();
        }
        found
    }
}

fn between(value: i32, low: i32, high: i32) -> bool {
    (low..=high).contains(&value)
}

#[derive(Default)]
struct Day {
    parts: Vec<i32>,
    named_month: Option<i32>,
    iso: bool,
}

impl Day {
    fn add(&mut self, value: i32) -> bool {
        if self.parts.len() < 3 {
            self.parts.push(value);
            return true;
        }
        false
    }

    /// The year, the month from 0 and the day.
    fn write(mut self) -> Option<(i32, i32, i32)> {
        if self.parts.is_empty() {
            return None;
        }
        // The day and the month are 1 when the text has none.
        self.parts.resize(3, 1);
        let is_day = |value: i32| between(value, 1, 31);
        let (mut year, month, day);
        match self.named_month {
            None if self.iso || !is_day(self.parts[0]) => (year, month, day) = (self.parts[0], self.parts[1], self.parts[2]),
            None => (month, day, year) = (self.parts[0], self.parts[1], self.parts[2]),
            Some(named) if !is_day(self.parts[0]) => (year, month, day) = (self.parts[0], named, self.parts[1]),
            Some(named) => (day, month, year) = (self.parts[0], named, self.parts[1]),
        }
        if !self.iso {
            if between(year, 0, 49) {
                year += 2000;
            } else if between(year, 50, 99) {
                year += 1900;
            }
        }
        (between(month, 1, 12) && is_day(day)).then_some((year, month - 1, day))
    }
}

struct Time {
    parts: Vec<i32>,
    hour_offset: Option<i32>,
}

impl Time {
    fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    fn expects(&self, value: i32) -> bool {
        match self.parts.len() {
            1 | 2 => between(value, 0, 59),
            3 => between(value, 0, 999),
            _ => false,
        }
    }

    fn add(&mut self, value: i32) -> bool {
        if self.parts.len() < 4 {
            self.parts.push(value);
            return true;
        }
        false
    }

    fn add_last(&mut self, value: i32) -> bool {
        if !self.add(value) {
            return false;
        }
        self.parts.resize(4, 0);
        true
    }

    /// The hour, the minute, the second and the millisecond.
    fn write(mut self) -> Option<[i32; 4]> {
        self.parts.resize(4, 0);
        let [mut hour, minute, second, millisecond] = [self.parts[0], self.parts[1], self.parts[2], self.parts[3]];
        if let Some(offset) = self.hour_offset {
            if !between(hour, 0, 12) {
                return None;
            }
            hour = hour % 12 + offset;
        }
        let within = between(hour, 0, 23) && between(minute, 0, 59) && between(second, 0, 59) && between(millisecond, 0, 999);
        // The hour 24 is midnight, and nothing after it.
        (within || (hour == 24 && minute == 0 && second == 0 && millisecond == 0)).then_some([hour, minute, second, millisecond])
    }
}

struct Zone {
    sign: i32,
    hour: i32,
    minute: i32,
}

impl Zone {
    fn set(&mut self, hours: i32) {
        self.sign = if hours < 0 { -1 } else { 1 };
        self.hour = hours * self.sign;
        self.minute = 0;
    }

    fn expects(&self, value: i32) -> bool {
        self.hour != NONE && self.minute == NONE && between(value, 0, 59)
    }

    fn is_utc(&self) -> bool {
        self.hour == 0 && self.minute == 0
    }

    fn is_empty(&self) -> bool {
        self.hour == NONE
    }

    /// The seconds to the east of UTC, or nothing inside when the text names no zone. Nothing
    /// at all when they are more than V8 counts.
    fn write(&self) -> Option<Option<i64>> {
        if self.sign == NONE {
            return Some(None);
        }
        let hour = if self.hour == NONE { 0 } else { self.hour };
        let minute = if self.minute == NONE { 0 } else { self.minute };
        // V8 counts without a sign, in 32 bits, and refuses more than a small integer holds.
        let seconds = hour.unsigned_abs().wrapping_mul(3600).wrapping_add(minute.unsigned_abs().wrapping_mul(60));
        i32::try_from(seconds).ok().map(|seconds| Some(i64::from(seconds) * i64::from(self.sign)))
    }
}

/// The first three digits that count of a numeral, as the milliseconds of a second.
fn milliseconds(value: i32, length: usize) -> i32 {
    match length {
        1 => value * 100,
        2 => value * 10,
        3 => value,
        more => {
            let mut factor = 1;
            for _ in 3..more.min(9) {
                factor *= 10;
            }
            value / factor
        }
    }
}

/// The start of a text that is a date and a time of ISO 8601, as far as it goes: the token
/// where the reader of everything else goes on, [`Token::End`] when the whole text was one,
/// and [`Token::Invalid`] when its time is wrong.
fn iso(scanner: &mut Scanner, day: &mut Day, time: &mut Time, zone: &mut Zone) -> Token {
    if scanner.peek().is_sign() {
        let sign = scanner.take();
        let Some(year) = scanner.peek().fixed(6) else { return sign };
        let negative = sign.is_symbol(b'-');
        if negative && year == 0 {
            return sign;
        }
        scanner.take();
        day.add(if negative { -year } else { year });
    } else if let Some(year) = scanner.peek().fixed(4) {
        scanner.take();
        day.add(year);
    } else {
        return scanner.take();
    }
    if scanner.skip(b'-') {
        let Some(month) = scanner.peek().fixed(2).filter(|month| between(*month, 1, 12)) else { return scanner.take() };
        scanner.take();
        day.add(month);
        if scanner.skip(b'-') {
            let Some(date) = scanner.peek().fixed(2).filter(|date| between(*date, 1, 31)) else { return scanner.take() };
            scanner.take();
            day.add(date);
        }
    }
    if !matches!(scanner.peek(), Token::Word(Word::Time, ..)) {
        if scanner.peek() != Token::End {
            return scanner.take();
        }
    } else {
        scanner.take();
        let Some(hour) = scanner.peek().fixed(2).filter(|hour| between(*hour, 0, 24)) else { return Token::Invalid };
        // 24:00, with nothing but zeros after it, is the midnight that ends the day.
        let midnight = hour == 24;
        scanner.take();
        time.add(hour);
        if !scanner.skip(b':') {
            return Token::Invalid;
        }
        let fits = |value: i32| between(value, 0, 59) && !(midnight && value > 0);
        let Some(minute) = scanner.peek().fixed(2).filter(|minute| fits(*minute)) else { return Token::Invalid };
        scanner.take();
        time.add(minute);
        if scanner.skip(b':') {
            let Some(second) = scanner.peek().fixed(2).filter(|second| fits(*second)) else { return Token::Invalid };
            scanner.take();
            time.add(second);
            if scanner.skip(b'.') {
                let Token::Number(value, length) = scanner.peek() else { return Token::Invalid };
                if midnight && value > 0 {
                    return Token::Invalid;
                }
                scanner.take();
                time.add(milliseconds(value, length));
            }
        }
        if scanner.peek().is_z() {
            scanner.take();
            zone.set(0);
        } else if scanner.peek().is_sign() {
            zone.sign = if scanner.take().is_symbol(b'+') { 1 } else { -1 };
            if let Some(both) = scanner.peek().fixed(4) {
                // +hhmm.
                scanner.take();
                let (hour, minute) = (both / 100, both % 100);
                if !between(hour, 0, 23) || !between(minute, 0, 59) {
                    return Token::Invalid;
                }
                (zone.hour, zone.minute) = (hour, minute);
            } else {
                // +hh:mm.
                let Some(hour) = scanner.peek().fixed(2).filter(|hour| between(*hour, 0, 23)) else { return Token::Invalid };
                scanner.take();
                zone.hour = hour;
                if !scanner.skip(b':') {
                    return Token::Invalid;
                }
                let Some(minute) = scanner.peek().fixed(2).filter(|minute| between(*minute, 0, 59)) else { return Token::Invalid };
                scanner.take();
                zone.minute = minute;
            }
        }
        if scanner.peek() != Token::End {
            return Token::Invalid;
        }
    }
    // A day without a time is in UTC. A day with a time and no zone is in the zone of the
    // machine, which is said below.
    if zone.is_empty() && time.is_empty() {
        zone.set(0);
    }
    day.iso = true;
    Token::End
}

/// The days since 1970 of a day of the calendar, the month from 0. A day past the end of its
/// month is in the next one, as `MakeDay` of JavaScript counts.
fn days(year: i32, month: i32, day: i32) -> i64 {
    let (year, month) = (i64::from(year), i64::from(month) + 1);
    let shifted = if month <= 2 { year - 1 } else { year };
    let era = shifted.div_euclid(400);
    let year_of_era = shifted.rem_euclid(400);
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5;
    era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468 + i64::from(day) - 1
}

/// `Date.parse(text)`: the milliseconds since 1970, or nothing where JavaScript gives `NaN`.
pub(super) fn parse(text: &str) -> Option<i64> {
    let mut scanner = Scanner::new(text);
    let mut day = Day::default();
    let mut time = Time { parts: Vec::new(), hour_offset: None };
    let mut zone = Zone { sign: NONE, hour: NONE, minute: NONE };
    let mut token = iso(&mut scanner, &mut day, &mut time, &mut zone);
    if token == Token::Invalid {
        return None;
    }
    let mut has_number = !day.parts.is_empty();
    // What is left is read as the browsers always read a date: any order, and words.
    while token != Token::End {
        match token {
            Token::Number(value, _) => {
                has_number = true;
                if scanner.skip(b':') {
                    if scanner.skip(b':') {
                        // 12::30.
                        if !time.is_empty() {
                            return None;
                        }
                        time.add(value);
                        time.add(0);
                    } else {
                        if !time.add(value) {
                            return None;
                        }
                        if scanner.peek().is_symbol(b'.') {
                            scanner.take();
                        }
                    }
                } else if scanner.skip(b'.') && time.expects(value) {
                    time.add(value);
                    let Token::Number(fraction, length) = scanner.peek() else { return None };
                    scanner.take();
                    time.add_last(milliseconds(fraction, length));
                } else if zone.expects(value) {
                    zone.minute = value;
                } else if time.expects(value) {
                    time.add_last(value);
                    // The end, white space, Z or a sign must follow the last part of a time.
                    let after = scanner.peek();
                    if !(after == Token::End || after == Token::Space || after.is_z() || after.is_sign()) {
                        return None;
                    }
                } else {
                    if !day.add(value) {
                        return None;
                    }
                    scanner.skip(b'-');
                }
            }
            Token::Word(kind, value, _) => {
                if kind == Word::AmPm && !time.is_empty() {
                    time.hour_offset = Some(value);
                } else if kind == Word::Month {
                    day.named_month = Some(value);
                    scanner.skip(b'-');
                } else if kind == Word::Zone && has_number {
                    zone.set(value);
                } else if has_number || scanner.peek().is_number() {
                    // A word that means nothing may only come before the first number, and
                    // not against it.
                    return None;
                }
            }
            sign if sign.is_sign() && (zone.is_utc() || !time.is_empty()) => {
                // A distance from UTC, after UTC or after a time.
                zone.sign = if sign.is_symbol(b'+') { 1 } else { -1 };
                let (mut value, mut length) = (0, 0);
                if let Token::Number(number, had) = scanner.peek() {
                    scanner.take();
                    (value, length) = (number, had);
                }
                has_number = true;
                if scanner.peek().is_symbol(b':') {
                    zone.hour = value;
                    zone.minute = NONE;
                } else if length == 1 || length == 2 {
                    zone.hour = value;
                    zone.minute = 0;
                } else if length == 3 || length == 4 {
                    zone.hour = value / 100;
                    zone.minute = value % 100;
                } else {
                    return None;
                }
            }
            other if (other.is_sign() || other.is_symbol(b')')) && has_number => return None,
            _ => {}
        }
        token = scanner.take();
    }
    let (year, month, date) = day.write()?;
    // A year that no date of JavaScript reaches, before the days are counted in 64 bits.
    if !between(year, -400_000, 400_000) {
        return None;
    }
    let [hour, minute, second, millisecond] = time.write()?;
    let offset = zone.write()?;
    let within_day = i64::from(hour) * 3_600_000 + i64::from(minute) * 60_000 + i64::from(second) * 1000 + i64::from(millisecond);
    // Without a zone the moment is in the zone of the machine for JavaScript, and in UTC here.
    let moment = days(year, month, date) * 86_400_000 + within_day - offset.unwrap_or(0) * 1000;
    // What a date of JavaScript holds: a hundred million days around 1970.
    (moment.abs() <= 8_640_000_000_000_000).then_some(moment)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_wiki_asks_for() {
        assert_eq!(parse("2026-12-23T18:00:00Z"), Some(1_798_048_800_000));
        assert_eq!(parse("2026-12-23T18:00:00.250+02:00"), Some(1_798_041_600_250));
        assert_eq!(parse("2026-12-23"), Some(1_797_984_000_000));
        assert_eq!(parse("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse("yesterday"), None);
        assert_eq!(parse(""), None);
    }

    /// What `Date.parse` of Node answered for each text of `tests/node/mcp.json`, with the
    /// clock of the process in UTC.
    #[test]
    fn reads_every_text_as_node_does() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!("../../tests/node/mcp.json")).expect("the fixture is JSON");
        let moments = fixture["moments"].as_array().expect("the fixture has moments");
        assert!(moments.len() > 350);
        let different: Vec<String> = moments
            .iter()
            .filter_map(|one| {
                let (text, expected) = (one[0].as_str().unwrap_or_default(), one[1].as_i64());
                (parse(text) != expected).then(|| format!("{text:?}: node {expected:?}, rust {:?}", parse(text)))
            })
            .collect();
        assert!(different.is_empty(), "{} of {} moments differ:\n{}", different.len(), moments.len(), different.join("\n"));
    }

    #[test]
    fn reads_the_other_forms_of_a_browser() {
        assert_eq!(parse("Wed, 23 Dec 2026 18:00:00 GMT"), Some(1_798_048_800_000));
        assert_eq!(parse("Dec 23 2026 6:00 PM UTC"), Some(1_798_048_800_000));
        assert_eq!(parse("12/23/2026 18:00 UTC"), Some(1_798_048_800_000));
        assert_eq!(parse("2026-12-23T25:00:00Z"), None);
    }
}
