//! The address of a link, as markdown-it 15 checks it and writes it: `validateLink`,
//! `normalizeLink` and `normalizeLinkText` of markdown-it, on the package mdurl 2.1.0 (a reader
//! of addresses taken from an old Node, and the escapes with `%`).
//!
//! The package is ported as it is, with what looks odd in it: a browser reads an address in
//! another way, but the `href` of a page must be the same bytes as the Node server writes.
//! Where the JavaScript counts, it counts UTF-16 code units, and so does this file.

use std::fmt::Write as _;

use lonely_wiki_core::js;

use super::punycode;

/// Whether markdown-it lets an address be a link. `javascript:`, `vbscript:`, `file:` and
/// `data:` are refused, but for the four kinds of image that a `data:` address may carry.
pub(crate) fn validate_link(url: &str) -> bool {
    // The JavaScript lowers the whole address first. The only letters outside ASCII that
    // lower to ASCII are the Kelvin sign, to a `k` that none of these words has, and the
    // dotted capital I, to an `i` with a mark after it that breaks the word. So comparing
    // without the case of ASCII gives the same answer.
    let text = js::trim(url);
    let bad = ["vbscript:", "javascript:", "file:", "data:"].iter().any(|scheme| starts_with_ignoring_case(text, scheme));
    if !bad {
        return true;
    }
    ["data:image/gif;", "data:image/png;", "data:image/jpeg;", "data:image/webp;"]
        .iter()
        .any(|start| starts_with_ignoring_case(text, start))
}

fn starts_with_ignoring_case(text: &str, start: &str) -> bool {
    text.as_bytes().get(..start.len()).is_some_and(|head| head.eq_ignore_ascii_case(start.as_bytes()))
}

/// The schemes whose host markdown-it writes in Punycode. The comparison minds the case, as
/// the JavaScript does: the host of `HTTP://ü.de` is escaped with `%` and not coded.
const RECODE_HOSTNAME_FOR: [&str; 3] = ["http:", "https:", "mailto:"];

/// Whether the host of an address is one that markdown-it codes: there is a host, and no
/// scheme or one of the three.
fn recodes_host(parsed: &Url) -> bool {
    !parsed.hostname.is_empty() && (parsed.protocol.is_empty() || RECODE_HOSTNAME_FOR.contains(&parsed.protocol.as_str()))
}

/// An address as the `href` of a link carries it: the host in Punycode, and everything that
/// an address may not hold escaped with `%`.
pub(crate) fn normalize_link(url: &str) -> String {
    let mut parsed = parse(url);
    if recodes_host(&parsed)
        && let Some(ascii) = punycode::to_ascii(&parsed.hostname)
    {
        parsed.hostname = ascii;
    }
    for part in [&mut parsed.auth, &mut parsed.hostname, &mut parsed.pathname, &mut parsed.search, &mut parsed.hash] {
        if !part.is_empty() {
            *part = encode(part);
        }
    }
    format(&parsed)
}

/// An address as a person reads it: the host in its own letters, and the escapes read back
/// where that changes no meaning.
pub(crate) fn normalize_link_text(url: &str) -> String {
    let mut parsed = parse(url);
    if recodes_host(&parsed)
        && let Some(unicode) = punycode::to_unicode(&parsed.hostname)
    {
        parsed.hostname = unicode;
    }
    // The marks that divide an address stay escaped, and so does `%` itself.
    decode(&format(&parsed), ";/?:@&=+$,#%")
}

/// The parts of an address. An empty part is a part that the address does not have: the
/// JavaScript tells `null` from `""`, and treats both the same wherever it reads them.
#[derive(Debug, Default)]
struct Url {
    protocol: String,
    slashes: bool,
    auth: String,
    port: String,
    hostname: String,
    hash: String,
    search: String,
    pathname: String,
}

/// The schemes that always have `//` and a host. Only in lower case, as the package lists them.
fn slashed(protocol: &str) -> bool {
    matches!(protocol, "http:" | "https:" | "ftp:" | "gopher:" | "file:")
}

/// The characters that are never part of a host.
const NON_HOST: [char; 19] = ['%', '/', '?', ';', '#', '\'', '{', '}', '|', '\\', '^', '`', '<', '>', '"', ' ', '\r', '\n', '\t'];

/// Whether a character may stand in a label of a host.
fn in_host_part(character: char) -> bool {
    character.is_ascii_alphanumeric() || matches!(character, '+' | '_' | '-')
}

/// `parse(url, true)` of mdurl: `//` starts a host even without a scheme.
fn parse(url: &str) -> Url {
    let mut parsed = Url::default();
    let mut rest = js::trim(url).to_owned();

    // `^([a-z0-9.+-]+:)`, without minding the case.
    let scheme = rest.bytes().take_while(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-')).count();
    if scheme > 0 && rest.as_bytes().get(scheme) == Some(&b':') {
        parsed.protocol = rest[..=scheme].to_owned();
        rest.drain(..=scheme);
    }
    let has_protocol = !parsed.protocol.is_empty();
    // The package knows `javascript:` as a scheme without a host only in lower case.
    let hostless = parsed.protocol == "javascript:";

    let slashes = rest.starts_with("//");
    if slashes && !hostless {
        rest.drain(..2);
        parsed.slashes = true;
    }

    if !hostless && (slashes || (has_protocol && !slashed(&parsed.protocol))) {
        // The first `/`, `?` or `#` ends the host. An `@` before it ends the name and the
        // password, and the last `@` decides: `http://a@b@c/` is `a@b` at `c`.
        let host_end = rest.find(['/', '?', '#']);
        let at_sign = match host_end {
            Some(end) => rest[..end].rfind('@'),
            None => rest.rfind('@'),
        };
        if let Some(at) = at_sign {
            parsed.auth = rest[..at].to_owned();
            rest.drain(..=at);
        }

        let mut host_end = rest.find(NON_HOST).unwrap_or(rest.len());
        if host_end > 0 && rest.as_bytes()[host_end - 1] == b':' {
            host_end -= 1;
        }
        let host: String = rest.drain(..host_end).collect();
        parse_host(&mut parsed, &host);

        let ipv6 = parsed.hostname.starts_with('[') && parsed.hostname.ends_with(']');
        if !ipv6 {
            let parts: Vec<&str> = parsed.hostname.split('.').collect();
            for (index, part) in parts.iter().enumerate() {
                // A label is letters, digits, `+`, `_` and `-`, at most 63. A letter outside
                // ASCII counts as one that may stand there, once for each UTF-16 unit.
                let fits = js::len16(part) <= 63 && part.chars().all(|character| !character.is_ascii() || in_host_part(character));
                if part.is_empty() || fits {
                    continue;
                }
                // The host ends inside this label: its start stays, and the rest goes to the path.
                let mut valid: Vec<&str> = parts[..index].to_vec();
                let mut not_host: Vec<&str> = parts[index + 1..].to_vec();
                // `^([+a-z0-9A-Z_-]{0,63})(.*)$`: a `.` of JavaScript stops at the end of a
                // line, so a label with one matches nothing and is dropped whole.
                if !part.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
                    let start = part.chars().take(63).take_while(|&character| in_host_part(character)).count();
                    valid.push(&part[..start]);
                    not_host.insert(0, &part[start..]);
                }
                if !not_host.is_empty() {
                    rest = not_host.join(".") + &rest;
                }
                parsed.hostname = valid.join(".");
                break;
            }
        }

        if js::len16(&parsed.hostname) > 255 {
            parsed.hostname.clear();
        }
        // The brackets of an IPv6 address are not part of the host. `[` alone is both the
        // first and the last character, and nothing is left of it.
        if ipv6 {
            let inner = parsed.hostname.get(1..parsed.hostname.len().saturating_sub(1)).unwrap_or_default().to_owned();
            parsed.hostname = inner;
        }
    }

    if let Some(hash) = rest.find('#') {
        parsed.hash = rest.split_off(hash);
    }
    if let Some(question) = rest.find('?') {
        parsed.search = rest.split_off(question);
    }
    parsed.pathname = rest;
    parsed
}

/// Takes the port off the end of a host: `:[0-9]*$`.
fn parse_host(parsed: &mut Url, host: &str) {
    let mut host = host;
    if let Some(colon) = host.rfind(':')
        && host[colon + 1..].bytes().all(|byte| byte.is_ascii_digit())
    {
        parsed.port = host[colon + 1..].to_owned();
        host = &host[..colon];
    }
    host.clone_into(&mut parsed.hostname);
}

/// The parts of an address put together again.
fn format(url: &Url) -> String {
    let mut result = String::new();
    result.push_str(&url.protocol);
    if url.slashes {
        result.push_str("//");
    }
    if !url.auth.is_empty() {
        result.push_str(&url.auth);
        result.push('@');
    }
    if url.hostname.contains(':') {
        // An IPv6 address.
        result.push('[');
        result.push_str(&url.hostname);
        result.push(']');
    } else {
        result.push_str(&url.hostname);
    }
    if !url.port.is_empty() {
        result.push(':');
        result.push_str(&url.port);
    }
    result.push_str(&url.pathname);
    result.push_str(&url.search);
    result.push_str(&url.hash);
    result
}

/// `encode(string)` of mdurl with its defaults: everything is escaped with `%` but letters,
/// digits and the marks that an address uses, and an escape that is already there is kept.
fn encode(text: &str) -> String {
    const KEPT: &[u8] = b";/?:@&=+$,-_.!~*'()#";
    let bytes = text.as_bytes();
    let mut result = String::with_capacity(text.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        // `%` with two hexadecimal digits after it is an escape already.
        if byte == b'%' && bytes.get(index + 1..index + 3).is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit)) {
            result.push_str(&text[index..index + 3]);
            index += 3;
            continue;
        }
        if byte.is_ascii_alphanumeric() || KEPT.contains(&byte) {
            result.push(char::from(byte));
        } else {
            // A byte of ASCII, or one byte of a character of UTF-8, as `encodeURIComponent` writes it.
            let _ = write!(result, "%{byte:02X}");
        }
        index += 1;
    }
    result
}

/// `decode(string, exclude)` of mdurl: the escapes with `%` read back as UTF-8, but those of
/// the characters in `exclude`, which are written again with capital digits. A byte that is
/// not UTF-8 becomes the replacement character, counted as the package counts.
fn decode(text: &str, exclude: &str) -> String {
    let bytes = text.as_bytes();
    let mut result = String::with_capacity(text.len());
    let mut index = 0;
    let mut plain = 0;
    while index < bytes.len() {
        let escapes = escapes_at(bytes, index);
        if escapes.is_empty() {
            index += 1;
            continue;
        }
        result.push_str(&text[plain..index]);
        decode_run(&escapes, exclude, &mut result);
        index += escapes.len() * 3;
        plain = index;
    }
    result.push_str(&text[plain..]);
    result
}

/// The bytes of the run of escapes that starts at a place: `(%[a-f0-9]{2})+`.
fn escapes_at(bytes: &[u8], mut index: usize) -> Vec<u8> {
    let mut run = Vec::new();
    while bytes.get(index) == Some(&b'%') {
        let Some(pair) = bytes.get(index + 1..index + 3) else { break };
        let (Some(high), Some(low)) = (char::from(pair[0]).to_digit(16), char::from(pair[1]).to_digit(16)) else { break };
        run.push(u8::try_from(high * 16 + low).unwrap_or_default());
        index += 3;
    }
    run
}

/// One run of escaped bytes, read as the package reads it.
fn decode_run(run: &[u8], exclude: &str, result: &mut String) {
    const BAD: char = char::REPLACEMENT_CHARACTER;
    let at = |index: usize| run.get(index).copied().map(u32::from);
    let follows = |byte: Option<u32>| byte.filter(|byte| byte & 0xC0 == 0x80);
    let mut index = 0;
    while let Some(first) = at(index) {
        if first < 0x80 {
            let character = char::from_u32(first).unwrap_or(BAD);
            if exclude.contains(character) {
                let _ = write!(result, "%{first:02X}");
            } else {
                result.push(character);
            }
            index += 1;
            continue;
        }
        // Two bytes: 110xxxxx 10xxxxxx.
        if first & 0xE0 == 0xC0
            && let Some(second) = follows(at(index + 1))
        {
            let point = ((first << 6) & 0x7C0) | (second & 0x3F);
            if point < 0x80 {
                result.extend([BAD; 2]);
            } else {
                result.push(char::from_u32(point).unwrap_or(BAD));
            }
            index += 2;
            continue;
        }
        // Three bytes: 1110xxxx 10xxxxxx 10xxxxxx.
        if first & 0xF0 == 0xE0
            && let (Some(second), Some(third)) = (follows(at(index + 1)), follows(at(index + 2)))
        {
            let point = ((first << 12) & 0xF000) | ((second << 6) & 0xFC0) | (third & 0x3F);
            if point < 0x800 || (0xD800..=0xDFFF).contains(&point) {
                result.extend([BAD; 3]);
            } else {
                result.push(char::from_u32(point).unwrap_or(BAD));
            }
            index += 3;
            continue;
        }
        // Four bytes: 11110xxx 10xxxxxx 10xxxxxx 10xxxxxx.
        if first & 0xF8 == 0xF0
            && let (Some(second), Some(third), Some(fourth)) = (follows(at(index + 1)), follows(at(index + 2)), follows(at(index + 3)))
        {
            let point = ((first << 18) & 0x1C_0000) | ((second << 12) & 0x3_F000) | ((third << 6) & 0xFC0) | (fourth & 0x3F);
            if (0x1_0000..=0x10_FFFF).contains(&point) {
                result.push(char::from_u32(point).unwrap_or(BAD));
            } else {
                result.extend([BAD; 4]);
            }
            index += 4;
            continue;
        }
        result.push(BAD);
        index += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::{normalize_link, normalize_link_text, validate_link};

    #[test]
    fn answers_as_markdown_it_does() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/markdown/links-urls.json");
        let fixture: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let cases = fixture["cases"].as_array().unwrap();
        assert!(cases.len() > 5000, "the fixture has its cases");
        let mut wrong = Vec::new();
        for case in cases {
            let url = case["url"].as_str().unwrap();
            let expected = (case["valid"].as_bool().unwrap(), case["link"].as_str().unwrap(), case["text"].as_str().unwrap());
            let (link, text) = (normalize_link(url), normalize_link_text(url));
            if (validate_link(url), link.as_str(), text.as_str()) != expected {
                wrong.push(format!("{url:?}: expected {expected:?}, answered {:?}", (validate_link(url), link, text)));
            }
        }
        assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
    }

    #[test]
    fn refuses_an_address_that_runs_a_script() {
        assert!(!validate_link("javascript:alert(1)"));
        assert!(!validate_link("  JaVaScRiPt:alert(1)"));
        assert!(!validate_link("vbscript:x") && !validate_link("file:///etc/passwd") && !validate_link("data:text/html,x"));
        assert!(validate_link("data:image/png;base64,AAAA") && validate_link("https://example.com") && validate_link("java script:x"));
    }

    #[test]
    fn writes_an_address_for_a_machine_and_for_a_person() {
        assert_eq!(normalize_link("http://münchen.de/a b?é#ü"), "http://xn--mnchen-3ya.de/a%20b?%C3%A9#%C3%BC");
        assert_eq!(normalize_link_text("http://xn--mnchen-3ya.de/a%20b?%C3%A9%2F"), "http://münchen.de/a b?é%2F");
        // An escape that is not UTF-8 is shown as the replacement character, and kept in the address.
        assert_eq!(normalize_link("/%FF%zz"), "/%FF%25zz");
        assert_eq!(normalize_link_text("/%FF%zz"), "/\u{fffd}%zz");
    }
}
