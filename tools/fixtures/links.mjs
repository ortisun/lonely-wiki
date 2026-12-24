// Writes the cases that the Rust port of the link libraries must answer as the JavaScript does:
// linkify-it, mdurl, punycode.js and uc.micro, as markdown-it 15 configures and calls them.
//
//   node tools/fixtures/links.mjs            writes fixtures/markdown/links-*.json
//   node tools/fixtures/links.mjs --tables   also writes crates/server/src/markdown/unicode.rs
//
// The answers come from the packages that the Node server runs, found from apps/server. The
// inputs are written here or made by a generator with a fixed seed, so two runs write the
// same bytes. `crates/server/src/markdown/{linkify,mdurl,punycode,unicode}.rs` read the files.
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "../..");
const server = createRequire(join(root, "apps/server/package.json"));

/** The folder of a package, as another package sees it. */
const folderOf = (name, from) => dirname(from.resolve(`${name}/package.json`));
/** A package as `import` gives it, since the server imports markdown-it and not `require`s it. */
async function load(folder) {
  const manifest = JSON.parse(readFileSync(join(folder, "package.json"), "utf8"));
  const entry = manifest.exports?.["."]?.import;
  const file = typeof entry === "string" ? entry : (entry?.default ?? manifest.module ?? manifest.main);
  return { module: await import(pathToFileURL(join(folder, file)).href), version: manifest.version };
}

const markdownItFolder = folderOf("markdown-it", server);
const inside = createRequire(join(markdownItFolder, "package.json"));
const markdownIt = await load(markdownItFolder);
const linkifyIt = await load(folderOf("linkify-it", inside));
const mdurl = await load(folderOf("mdurl", inside));
const punycode = await load(folderOf("punycode.js", inside));
const ucmicro = await load(folderOf("uc.micro", inside));

// The same options as apps/server/src/markdown.ts. The linkifier is the one markdown-it makes.
const md = new markdownIt.module.default({ html: false, linkify: true });
const linkify = md.linkify;

const made = (what) =>
  `Made by \`node tools/fixtures/links.mjs\` from ${what}. Do not edit: change the script and run it again.`;

// ---------------------------------------------------------------------------------------------
// A generator of numbers with a fixed seed (mulberry32), so the cases are the same at each run.
function seeded(seed) {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const pick = (random, list) => list[Math.floor(random() * list.length)];
const unique = (list) => [...new Set(list)];

// ---------------------------------------------------------------------------------------------
// The classes of uc.micro, as ranges of code points.
function rangesOf(pattern) {
  const whole = new RegExp(`^(?:${pattern.source})$`);
  const ranges = [];
  let start = -1;
  for (let point = 0; point <= 0x110000; point++) {
    const surrogate = point >= 0xd800 && point <= 0xdfff;
    const inside = point < 0x110000 && !surrogate && whole.test(String.fromCodePoint(point));
    if (inside && start < 0) start = point;
    if (!inside && start >= 0) {
      ranges.push([start, point - 1]);
      start = -1;
    }
  }
  return ranges;
}
// `Cf` and `Any` of the package are left out: markdown-it and its linkifier never ask about them.
const classes = { P: rangesOf(ucmicro.module.P), S: rangesOf(ucmicro.module.S), Z: rangesOf(ucmicro.module.Z), Cc: rangesOf(ucmicro.module.Cc) };

// ---------------------------------------------------------------------------------------------
// The addresses and the texts around them.
const schemes = ["http://", "https://", "ftp://", "//", "mailto:", "HTTP://", "Https://", "hTTpS://", "FTP://", "MAILTO:", "MailTo:", "http:", "https:/", "ftp:", "git://", "ssh://", "file://", "javascript:", "data:", "http:///", "http:\\\\", "mailto://", "skype:", "tel:"];
const hosts = [
  "example.com", "a.b", "a", "localhost", "LOCALHOST", "www.example.org", "sub.domain.example.co.uk", "example", "x.y.z.w.v.u.t.s.r.q.p.o", "a.b.c.d.e.f.g.h.i.j.k.l.m",
  "[::1]", "[2001:db8::1]", "[2001:0db8:85a3:0000:0000:8a2e:0370:7334]", "[::ffff:192.168.0.1]", "[1::]", "[::]", "[1:2:3:4:5:6:7:8]", "[1:2:3:4:5:6:7:8:9]", "[fe80::1%25eth0]", "[::g]", "[IPv6:::1]", "[ipv6:2001:db8::1]",
  "192.168.0.1", "256.1.1.1", "1.2.3", "127.0.0.1", "0.0.0.0", "999.999.999.999",
  "xn--80ak6aa92e.com", "XN--80AK6AA92E.COM", "xn--", "xn--a", "a.xn--p1ai",
  "пример.рф", "münchen.de", "MÜNCHEN.DE", "例え.jp", "bücher.example", "ドメイン.テスト", "a\u0301.com", "😀.ws", "i❤.ws", "𝒶𝒷.com", "ſ.com", "\u212a.com",
  "a-b.c", "-a.b", "a-.b", "a--b.c", "a_b.c", "_a.b", "a..b", ".a.b", "a.b.", "a.b..", "a.-b", "a.b-", "a.b_", "a.b--c",
  "a".repeat(63) + ".com", "a".repeat(64) + ".com", "é".repeat(63) + ".com", "é".repeat(64) + ".com", "x." + "b".repeat(62) + "-c", "a.b.c.d.e.f.g.h.i.j.k", "a.b.c.d.e", "a.b.c.d.e.f",
  "exa mple.com", "example.com.", "example.c", "example.museum", "example.onion", "EXAMPLE.COM", "ExAmPlE.cOm", "a.b:80", "a.b:", "１.com", "a。b", "a．b", "a｡b",
];
const ports = ["", "", "", ":80", ":8080", ":65535", ":65536", ":99999", ":0", ":", ":00080", ":6553", ":66000", ":70000", ":123456", ":8x", ":-1", ":80:80"];
const auths = ["", "", "", "user@", "user:pass@", "u:p:q@", "a@b@", "user%40x@", "üser@", ":@", "@"];
const paths = [
  "", "", "/", "/a", "/a/b/c", "/a/b/", "//", "/a//b", "?", "?q", "?q=1&r=2", "#", "#frag", "#a#b", "/?#", "/a?b#c", "/index.html", "/a.b.c", "/a..b", "/a...", "/a....b", "/a.", "/a.)", "/a..", "/." + ".".repeat(25) + "b", "/a.:b", "/..:x",
  "/a(b)c", "/a(b", "/a)b", "/(a(b(c(d)e)f)g)", "/(a(b(c(d(e)f)g)h)i)", "/((((((x))))))", "/a(b)(c)", "/()", "/(", "/)", "/a[b]c", "/[", "/]", "/[[x]]", "/a[b", "/[a[b[c[d]]]]", "/[a[b[c[d[e]]]]]", "/{x}", "/{", "/}", "/{a{b}c}", "/a{b",
  '/"q"', '/"q', '/""', '/"a b"', "/'q'", "/'q", "/''", "/a'b", "/a's", "/'", "/a':b", "/a'-b", '/"' + "x".repeat(100) + '"', '/"' + "x".repeat(101) + '"', "/'" + "x".repeat(100) + "'", "/'" + "x".repeat(101) + "'",
  "/a!", "/a!!", "/a!b", "/a!!!b", "/a!" + "!".repeat(20) + "b", "/a?b?c", "/a??b", "/a?", "/a??", "/a,b", "/a,", "/a,,b", "/a;b", "/a;", "/a;;b", "/a-b", "/a-", "/a--b", "/a---b", "/-" + "-".repeat(21) + "b", "/a:b", "/a:", "/a::b",
  "/~user", "/a%20b", "/a%zzb", "/a%", "/a%2", "/%E4%BD%A0", "/a@b", "/a&b=c", "/a=b", "/a_b", "/a*b", "/a**", "/a*", "/a\\b", "/a|b", "/a<b", "/a>b", "/a｜b", "/a b", "/a\tb", "/a\u00a0b", "/a\u2028b",
  "/日本語", "/パス/ファイル", "/😀", "/a😀b", "/é", "/a\u0301", "/𝒶", "/a𐄀b", "/a«b»", "/a„b“", "/a—b", "/a…", "/a…b", "/a。", "/a、b", "/x+y", "/x$y", "/x^y", "/x`y", "/x~", "/a/./b", "/a/../b", "/a.html)", "/a.html).", "/wiki/Foo_(bar)", "/wiki/Foo_(bar))", "/wiki/(Foo)_bar", "/a/(b)/c.", "/path/to/file.tar.gz", "/a#b(c)", "/a?b=(c)",
];
const mails = [
  "a@b.co", "first.last@example.org", "FIRST.LAST@EXAMPLE.ORG", "a..b@c.de", ".a@b.c", "a.@b.c", "'a'@b.c", "a+b@c.d", "a@[IPv6:::1]", "a@[ipv6:2001:db8::1]", "a@[::1]", "a@localhost", "a@b", "a@b.c-d", "a@b.c_d", "a@-b.c", "a@b-.c", "a@b..c", "a@b.c.", "a@b.c:8", "a@b.c/d",
  "a@xn--80ak6aa92e.com", "a@пример.рф", "почта@пример.рф", "ü@b.de", "a@bücher.de", "user@a.b.c.d.e", "user@a.b.c.d.e.f", "user@a.b.c.d.e.f.g", "a@b@c.d", "a@@b.c", "@b.c", "a@", "@", "a@b.c@d.e",
  "x".repeat(64) + "@b.co", "x".repeat(65) + "@b.co", "é" + "x".repeat(63) + "@b.co", " " + "x".repeat(64) + "@b.co", "a!#$%&'*+/=?^_`{|}~-b@c.de", "a(b)@c.de", "(a@b.co)", '"a"@b.co', '"a@b.co"', "<a@b.co>", "a@b.co>", "｜a@b.co", "mailto:a@b.co", "MAILTO:A@B.CO", "mailto:a", "mailto:@", "mailto:a@", "mailto:a@b", "mailto:a.b@c.d?subject=x", "mailto:a@b.co,c@d.eu",
  "a@b.xn--p1ai", "a@b.c" + "d".repeat(62), "a@b.c" + "d".repeat(63), "a@b." + "é".repeat(63), "a@b." + "é".repeat(64), "a@1.2.3.4", "a@b.1", "a_b@c_d.e", "a-b@c-d.e-f", "a@😀.ws",
];
const before = ["", "", "", " ", "(", "[", "{", "<", ">", '"', "'", "«", "“", "｜", "_", "-", ".", ",", ";", ":", "!", "?", "*", "~", "=", "+", "$", "^", "`", "|", "/", "\\", "@", "#", "%", "&", "\n", "\t", "\u00a0", "\u2028", "\u3000", "\u0085", "\u200b", "\u00ad", "x", "9", "é", "中", "😀", "𐄀", "see ", "see:", "url=", "at\u2014", "…", "¿", "։", "、"];
const after = ["", "", "", " ", ")", "]", "}", ">", "<", '"', "'", "»", "”", "｜", "_", "-", ".", ",", ";", ":", "!", "?", "*", "~", "=", "+", "/", "\\", "..", "...", "!!", "?!", ").", ".)", "),", "'s", '".', "\n", "\t", "\u00a0", "\u2028", "\u3000", "x", "é", "中", "😀", "𐄀", " and more", ", then", ". Next", "…", "。", "、", "--", "---", ":80", "@x.y", "#"];

/** An address made of the parts above. */
function address(random) {
  const kind = random();
  if (kind < 0.3) return pick(random, mails);
  const scheme = pick(random, schemes);
  return scheme + pick(random, auths) + pick(random, hosts) + pick(random, ports) + pick(random, paths);
}

const linkifyTexts = [];
// Every part alone, so that a part that fails is seen without the others.
for (const scheme of schemes) for (const host of ["example.com", "a", "[::1]", "a@b.co", ""]) linkifyTexts.push(scheme + host);
for (const host of hosts) linkifyTexts.push(`http://${host}`, `//${host}`, `see https://${host}/x.`, `mailto:a@${host}`, `a@${host}`);
for (const port of unique(ports)) linkifyTexts.push(`http://a.b${port}`, `http://a.b${port}/x`, `//a.b${port}`, `http://[::1]${port}/`, `http://localhost${port}`);
for (const auth of unique(auths)) linkifyTexts.push(`http://${auth}a.b/`, `//${auth}a.b`, `ftp://${auth}a.b`);
for (const path of unique(paths)) linkifyTexts.push(`http://a.b${path}`, `//a.b.c${path} `, `(https://x.org${path})`, `x https://x.org${path}, y`);
for (const mail of mails) linkifyTexts.push(mail, ` ${mail} `, `(${mail})`, `<${mail}>`, `"${mail}"`, `x${mail}`, `-${mail}.`, `mail ${mail}, ok`);
for (const one of unique(before)) linkifyTexts.push(`${one}http://a.b/c`, `${one}//a.b/c`, `${one}a@b.co`, `${one}mailto:a@b.co`, `${one}HTTPS://A.B`);
for (const one of unique(after)) linkifyTexts.push(`http://a.b/c${one}`, `http://a.b${one}`, `//a.b${one}`, `a@b.co${one}`, `mailto:a@b.co${one}`, `http://a.b/c?d=e${one}`);
linkifyTexts.push(
  "", " ", "plain words, nothing else", "a:b", "http", "http:", "http:/", "http://", "http:///", "http://.", "http://-", "://a.b", "x://a.b", "//", "///a.b", "////a.b", "a//b.c", "a://b.c", "http://a.b//c.d", "http://a.b http://c.d", "http://a.bhttp://c.d",
  "http://a.b,http://c.d", "http://a.b;//c.d", "//a.b//c.d", "/ //a.b", ": //a.b", "x: //a.b", "http://a.b?//c.d", "see http://a.b/x//y.z and //q.r", "mailto:a@b.co mailto:c@d.eu a@b.co", "a@b.co a@b.co", "a@b.co,c@d.eu;e@f.gh", "a@b.co/c@d.eu",
  "http://a.b/c@d.eu", "http://a@b.co", "http://a@b.co/x", "ftp://user:pw@a.b/x", "a@b.co http://c.d e@f.gh //i.j", "http://a.b a@b.co", "a@http://b.co", "a@b.co://x", "mailto:a@b.co//c.d", "x@y.z//a.b",
  "The page is at http://example.com/a_(b), and the mail is who@example.org.", "Visit HTTP://EXAMPLE.COM/PATH?Q=1#F now!", "<http://a.b>", "[http://a.b](x)", "**http://a.b**", "`http://a.b`", "http://a.b/**bold**", "http://a.b/*", "http://a.b/x*y*", "_http://a.b_", "~~http://a.b~~",
  "http://a.b/" + "x".repeat(300), "http://" + "a.".repeat(40) + "com", "a@" + "b.".repeat(40) + "com", "http://a.b/" + "(".repeat(6) + "x" + ")".repeat(6), "http://a.b/" + "[x".repeat(8) + "]".repeat(8), "http://a.b/(" + "x".repeat(1000) + ")", "http://a.b/(" + "x".repeat(1001) + ")",
  "http://a.b/[" + "(y)".repeat(334) + "]", "http://a.b/" + "é".repeat(200) + ".", "http://a.b/" + "😀".repeat(60) + "!", 'http://a.b/"' + "😀".repeat(50) + '"', 'http://a.b/"' + "😀".repeat(49) + 'x"', 'http://a.b/"' + "😀".repeat(50) + 'x"', "http://a.b/(" + "😀".repeat(500) + ")", "http://a.b/(" + "😀".repeat(500) + "x)",
  "http://a.b/" + "x".repeat(9990) + " end", "http://a.b/" + "x".repeat(9999) + " end", "http://a.b/" + "x".repeat(10000) + " end", "http://a.b/" + "x".repeat(10050) + " end", "see http://a.b/" + "y".repeat(9992) + "é and http://c.d/e", "mailto:a@b.co" + "/x".repeat(20),
  "x".repeat(70) + " a@b.co", "é".repeat(70) + "a@b.co", "😀".repeat(40) + " a@b.co", "😀".repeat(33) + "a@b.co", "(" + "x".repeat(63) + "@b.co", "(" + "x".repeat(64) + "@b.co", "(" + "x".repeat(65) + "@b.co",
  "\ufeffhttp://a.b", "\u0000http://a.b", "http://a.b\u0000", "http://a\u0000.b", "a\u0000@b.co", "http://a.b/\u0007x", "\u001fhttp://a.b/\u007f", "\u0080//a.b\u009f", "\u00adhttp://a.b", "\u200bhttp://a.b", "ſtp://a.b", "ftp://a.b", "\u212aTTP://a.b", "mailto:\u212a@b.co", "HTTPſ://a.b",
);
// A few thousand mixes: one to four addresses with what stands before, between and after them.
{
  const random = seeded(20261224);
  const words = ["", "", " ", " ", " and ", ", ", ". ", "\n", " (", ") ", ": ", " - ", "; ", "/", "…", " é ", " 中 ", "😀", "\t", "!", "?", "*", "_", "<", ">", "|", "'", '"'];
  for (let count = 0; count < 3200; count++) {
    let text = pick(random, before);
    const many = 1 + Math.floor(random() * 4);
    for (let index = 0; index < many; index++) text += address(random) + pick(random, after) + pick(random, words);
    linkifyTexts.push(text);
  }
}

/** A place counted in UTF-16 code units as a place counted in bytes of UTF-8, or null inside a character. */
function bytesAt(text, place) {
  const head = text.slice(0, place);
  return head.isWellFormed() ? Buffer.byteLength(head) : null;
}
function described(text, match) {
  if (!match) return null;
  const [index, lastIndex] = [bytesAt(text, match.index), bytesAt(text, match.lastIndex)];
  if (index === null || lastIndex === null) return undefined;
  return { schema: match.schema, index, lastIndex, text: match.text, url: match.url };
}

const linkifyCases = [];
let split = 0;
for (const text of unique(linkifyTexts)) {
  const found = linkify.match(text);
  const matches = found ? found.map((match) => described(text, match)) : null;
  const atStart = described(text, linkify.matchAtStart(text));
  // An address that ends inside a character of two units cannot be a text of Rust: left out and counted.
  if (atStart === undefined || matches?.some((match) => match === undefined)) {
    split++;
    continue;
  }
  linkifyCases.push({ text, test: linkify.test(text), match: matches, atStart });
}

// ---------------------------------------------------------------------------------------------
// The addresses that markdown-it checks, writes for a machine and writes for a person.
const urls = [];
for (const scheme of [...schemes, "", "JAVASCRIPT:", "javascript:", "JavaScript:", " javascript:", "\tjavascript:", "java\tscript:", "java script:", "javascript :", "\u0000javascript:", "javascript\u0000:", "vbscript:", "VBScript:", "file:", "FILE:///", "file://", "data:", "DATA:", "data:image/png;", "data:image/gif;base64,", "DATA:IMAGE/JPEG;", "data:image/webp;", "data:image/svg+xml;", "data:text/html;", "data:image/png,", " data:image/gif;", "\u00a0data:", "\ufeffjavascript:", "\u2028javascript:", "\u0085javascript:", "ĲAVASCRIPT:", "javaſcript:", "\u212aavascript:", "fİle:", "gopher://", "GOPHER://", "ws://", "x-y.z+w:", "1http://", "+:", ":", "::", "?:", "#:"])
  for (const rest of ["", "alert(1)", "//a.b/c", "a.b", "/x", "x@y.z", "//", "///x", "//a.b:80/c?d#e", "//u:p@a.b", "//[::1]:8/x", "//[::1", "//a.b:x", "//a.b:", "//:80", "?q", "#h", "%41", " x "]) urls.push(scheme + rest);
for (const host of hosts) for (const scheme of ["http://", "HTTP://", "https://", "mailto:", "mailto:a@", "//", "", "ftp://", "x:", "x://", "file://", "javascript://"]) urls.push(scheme + host, `${scheme}${host}/p?q#h`);
for (const path of unique(paths)) urls.push(`http://a.b${path}`, path, `x${path}`, `//a.b${path}`, `mailto:a@b.c${path}`);
for (const port of unique(ports)) urls.push(`http://a.b${port}`, `//a.b${port}/x`, `a.b${port}`, `http://[::1]${port}`, `http://ü.de${port}`);
for (const auth of unique(auths)) urls.push(`http://${auth}a.b/`, `//${auth}ü.de`, `${auth}a.b`, `mailto:${auth}a.b`, `x:${auth}a.b#c@d`);
for (const mail of mails) urls.push(mail, `mailto:${mail}`, `MAILTO:${mail}`, `http://${mail}`);
urls.push(
  "", " ", "\n", "a", "/", "//", "///", "?", "#", "%", "%%", "%2", "%2g", "%zz", "%41", "%e4%bd%a0", "%E4%BD%A0", "%E4%BD", "%E4", "%C3%A9", "%C3", "%C3%28", "%A9", "%FF", "%C0%80", "%C1%BF", "%E0%80%80", "%ED%A0%80", "%ED%BF%BF", "%EF%BF%BD", "%F0%9F%98%80", "%F0%9F%98", "%F0%80%80%80", "%F4%90%80%80", "%F8%88%80%80%80", "%25", "%2525", "%3B%2F%3F%3A%40%26%3D%2B%24%2C%23", "%3b%2f%3f%3a%40%26%3d%2b%24%2c%23", "%20", "%00", "%7F", "%0A", "a%20b%C3%A9c%F0%9F%98%80d%ZZe%", "%E4%BD%A0%E5%A5%BD", "%e4%BD%a0%41%zz%C3%A9%C3", "100%", "100%!", "a%b", "%%41", "%4", "%4%41",
  "http://a.b/é", "http://a.b/%C3%A9", "http://é.b/é?é#é", "http://a.b/😀?😀#😀", "http://a.b/ x", "http://a.b/\tx", "http://a.b/<x>", 'http://a.b/"x"', "http://a.b/`x`", "http://a.b/{x}", "http://a.b/|x|", "http://a.b/\\x", "http://a.b/^x", "http://a.b/'x'", "http://a.b/[x]", "http://a.b/;x", "http://a.b:80:90/x",
  "http://a b.c/", "http://a%20b.c/", "http://a%.c/", "http://a;b.c", "http://a'b.c", "http://a{b}.c", "http://a|b.c", "http://a\\b.c", "http://a^b.c", "http://a`b.c", "http://a<b>.c", 'http://a"b.c', "http://a\tb.c", "http://a\nb.c", "http://a\u2028b.c/x", "http://a\u2029b.c", "http://a\u00a0b.c", "http://a\u0000b.c", "http://a\u007fb.c", "http://a*b.c", "http://a!b.c", "http://a,b.c", "http://a=b.c", "http://a+b.c", "http://a_b.c", "http://a~b.c", "http://a$b.c", "http://a&b.c", "http://a(b).c", "http://a[b].c", "http://[a.b", "http://a.b]", "http://[]", "http://[:]", "http://[::1]x", "http://x[::1]",
  "http://" + "a".repeat(63) + ".b", "http://" + "a".repeat(64) + ".b", "http://" + "a".repeat(64) + "é.b", "http://" + "é".repeat(63) + ".b", "http://" + "é".repeat(64) + ".b", "http://" + "😀".repeat(31) + ".b", "http://" + "😀".repeat(32) + ".b", "http://x." + "a".repeat(70) + ".b/c", "http://" + "a.".repeat(127) + "b", "http://" + "a.".repeat(128) + "b", "http://" + "é.".repeat(127) + "b", "http://" + "é.".repeat(128) + "b", "http://" + "abcdefgh.".repeat(30) + "com/x",
  "http://a.b#c#d", "http://a.b?c?d", "http://a.b#c?d", "http://a.b?c#d?e#f", "http://a.b/?", "http://a.b/#", "http://a.b?", "http://a.b#", "http://?", "http://#", "http:///", "http://@", "http://@/", "http://a@", "http://a@/", "http://@a", "http://a@b@c", "http://a@b/c@d", "http://a/b@c", "http://a?b@c", "http://a#b@c", "http://a:b@c:d@e:f", "http://:@:/", "http://::", "http://:80", "http://a:", "http://a:/", "http://a::", "http://a:80:", "http://a:b", "http://a:8b",
  "HTTP://A.B/C", "Http://A.B/C?D#E", "HTTP://ü.de", "HTTPS://ü.de", "MAILTO:a@ü.de", "FTP://ü.de", "ftp://ü.de", "ws://ü.de", "//ü.de", "ü.de", "x://ü.de", "http://ÜBER.de", "http://xn--bcher-kva.example", "http://XN--BCHER-KVA.example", "http://xn--bcher-kva.xn--p1ai/", "mailto:a@xn--bcher-kva.example", "//xn--bcher-kva.example", "ftp://xn--bcher-kva.example", "x://xn--bcher-kva.example", "http://xn--.b", "http://xn--a.b", "http://xn--a-.b", "http://xn---.b", "http://xn--é.b", "http://xn--80ak6aa92e.com/é%20",
  "http://a。b", "http://a．b", "http://a｡b", "http://ü。de", "http://xn--bcher-kva。example", "http://a.b\u3002", "mailto:a@ü。de",
  "  http://a.b  ", "\nhttp://a.b\n", "\u00a0http://a.b\u00a0", "\ufeffhttp://a.b", "\u2028http://a.b", "\u0085http://a.b", "\u180ehttp://a.b", "\u200bhttp://a.b",
  "javascript:alert(1)", "javascript://a.b/%0Aalert(1)", "JAVASCRIPT:alert(1)", "javascript:é", "javascript:%E4", "jAvAsCrIpT:alert('é')", "vbscript:msgbox", "file:///etc/passwd", "file://host/x", "file:x", "FILE:x", "data:text/html,<script>alert(1)</script>", "data:image/png;base64,iVBOR", "data:IMAGE/PNG;base64,é", "data:image/jpeg;x", "data:image/jpg;x", "data:image/webp;x", "data:image/gif;x", "data:image/svg;x", "data:,", "data:x@y",
  "foo/bar", "foo:bar", "foo:/bar", "foo://bar", "foo:///bar", "foo:bar@baz", "foo.bar:baz", "foo+bar:baz", "foo-bar:baz", "1:2", "a:b:c", ":a", "a:", "a::", "a:b@c:d", "a@b:c", "c:\\x", "C:/x", "./a", "../a", "a/../b", "/a/b?c#d", "a b", "a\tb", "a\nb", "é", "😀", "é😀%C3%A9", "a?b c#d e", "?a=é&b=😀", "#é😀", "a#b#c?d", "a;b", "a'b", "~a", "a*b", "(a)", "a!b", "a,b", "a$b", "a&b=c", "a+b", "a=b", "[a]", "{a}", "<a>", '"a"', "`a`", "^a", "|a|", "\\a",
);
// Mixes of the same parts, and of bytes written as escapes.
{
  const random = seeded(77);
  const bytes = ["%41", "%7a", "%2F", "%2f", "%25", "%C3%A9", "%c3%a9", "%E4%BD%A0", "%F0%9F%98%80", "%C3", "%E4%BD", "%F0%9F", "%80", "%FF", "%C0%AF", "%ED%A0%80", "%", "%4", "%zz", "é", "😀", "a", "/", "?", "#", " ", "+", "&", "=", ";", ":", "@", "$", ","];
  for (let count = 0; count < 1100; count++) {
    const scheme = pick(random, ["", "", "http://", "https://", "HTTP://", "mailto:", "//", "x:", "ftp://", "javascript:", "data:", "file://"]);
    let text = scheme + (random() < 0.7 ? pick(random, auths) + pick(random, hosts) + pick(random, ports) : "") + pick(random, paths);
    const many = Math.floor(random() * 6);
    for (let index = 0; index < many; index++) text += pick(random, bytes);
    if (random() < 0.15) text = pick(random, [" ", "\n", "\u00a0", "\ufeff", "\t"]) + text + pick(random, [" ", "\n", ""]);
    urls.push(text);
  }
}
const urlCases = unique(urls).map((url) => ({ url, valid: md.validateLink(url), link: md.normalizeLink(url), text: md.normalizeLinkText(url) }));
let unpaired = urlCases.filter((one) => !one.link.isWellFormed() || !one.text.isWellFormed()).length;
const wellFormedUrls = urlCases.filter((one) => one.link.isWellFormed() && one.text.isWellFormed());

// ---------------------------------------------------------------------------------------------
// Punycode: a name of the internet as ASCII and back.
const names = [
  "", ".", "..", "a", "a.b", "example.com", "EXAMPLE.COM", "münchen.de", "MÜNCHEN.DE", "bücher.example", "пример.рф", "例え.jp", "ドメイン.テスト", "😀.ws", "i❤.ws", "𝒶𝒷.com", "a\u0301.com", "ü", "üü", "aü", "üa", "a-ü", "ü-a", "-ü-", "--ü", "ü--", "a.ü.b.ö.c", "ü.ü", "ß.de", "ǆ.com", "İ.com", "ı.com", "ſ.com", "\u212a.com",
  "a。b", "a．b", "a｡b", "ü。de", "ü．de｡x", "user@münchen.de", "üser@münchen.de", "a@b@ü.de", "@ü", "ü@", "@", "a@", "ü@ü@ü",
  "xn--", "xn--a", "xn---", "xn--mnchen-3ya.de", "XN--MNCHEN-3YA.DE", "Xn--Mnchen-3ya.de", "xn--mnchen-3ya", "xn--bcher-kva.example", "xn--e1afmkfd.xn--p1ai", "xn--r8jz45g.jp", "xn--eckwd4c7c.xn--zckzah", "xn--e28h.ws", "xn--i-7iq.ws", "xn--80ak6aa92e.com", "xn--a-.b", "xn--a-b.c", "xn--é", "xn--aé-b", "xn--é-a", "xn--9999999999", "xn--99999999", "xn--zzzzzzzz", "xn--a b", "xn--a_b", "xn--a.b", "xn--A", "xn--Z", "xn--0", "xn--9", "xn--zz", "xn--aa", "xn--ab", "xn--ba", "xn--b", "xn--c", "xn--d", "xn--z", "xn--y", "xn--10", "xn--1a", "xn--a1", "xn--a-a", "xn--a--", "xn----", "xn-----", "xn--\u212aa", "xn--a-\u212a", "xn--İ", "xn--tda", "xn--TDA", "xn--tda.xn--tda", "x.xn--tda.y", "xn--h28h", "xn--ls8h", "xn--bb", "xn--bbb", "xn--bbbb", "xn--bbbbb", "xn--0000", "xn--zzzz", "xn--zzzzzz", "xn--zzzzzzz", "xn--a-zzzzzz", "xn--ww0c", "xn--55qx5d", "xn--fiqs8s", "xn--3e0b707e", "xn--wgbh1c", "xn--mgbaam7a8h", "xn--ygbi2ammx", "xn--nqv7f", "xn--11b4c3d", "xn--q9jyb4c",
  "é".repeat(60), "é".repeat(300), "😀".repeat(40), "a".repeat(70) + "é", "é" + "a".repeat(70), "\u{10ffff}", "\u{10ffff}\u{10ffff}", "a\u{10ffff}b\u0080c", "\u0080", "\u007f", "\u00ff", "\uffff", "\ue000", "\ud7ff", "一二三四五六七八九十".repeat(8), "ـ", "ا", "אבג.il", "ไทย.th", "한국.kr", "ελληνικά.gr", "հայ.am", "ქართული.ge",
];
{
  const random = seeded(4242);
  const letters = ["a", "b", "z", "0", "9", "-", "A", "Z", "é", "ü", "ñ", "я", "中", "日", "😀", "𝒶", "ß", "\u0301", ".", ".", "。", "@"];
  for (let count = 0; count < 500; count++) {
    let name = random() < 0.4 ? "xn--" : "";
    const many = 1 + Math.floor(random() * 12);
    for (let index = 0; index < many; index++) name += pick(random, letters);
    names.push(name);
    // The ASCII form of a name, read back, and the same with one letter changed.
    try {
      const ascii = punycode.module.toASCII(name);
      names.push(ascii, ascii.replace(/.$/, pick(random, letters)), ascii.toUpperCase());
    } catch {}
  }
}
const tried = (call) => {
  try {
    const answer = call();
    return answer.isWellFormed() ? answer : undefined;
  } catch {
    return null;
  }
};
const punycodeCases = [];
for (const input of unique(names)) {
  const [ascii, unicode] = [tried(() => punycode.module.toASCII(input)), tried(() => punycode.module.toUnicode(input))];
  // A name that reads back as half of a pair cannot be a text of Rust: left out and counted.
  if (ascii === undefined || unicode === undefined) {
    unpaired++;
    console.log(`left out, half of a pair: toUnicode(${JSON.stringify(input)})`);
  }
  else punycodeCases.push({ input, ascii, unicode });
}

// ---------------------------------------------------------------------------------------------
const folder = join(root, "fixtures/markdown");
mkdirSync(folder, { recursive: true });
/** One case a line, so that a change of one answer is one line of a diff. */
function write(name, from, cases, more = {}) {
  const lines = cases.map((one) => `  ${JSON.stringify(one)}`).join(",\n");
  const head = Object.entries({ made: made(from), ...more }).map(([key, value]) => `"${key}": ${JSON.stringify(value)}`).join(",\n");
  const text = cases.length ? `{\n${head},\n"cases": [\n${lines}\n]\n}\n` : `{\n${head}\n}\n`;
  writeFileSync(join(folder, name), text);
  console.log(`${name}: ${cases.length ? `${cases.length} cases, ` : ""}${Buffer.byteLength(text)} bytes`);
}
const versions = `markdown-it ${markdownIt.version}`;
write("links-linkify.json", `linkify-it ${linkifyIt.version} as ${versions} makes it: \`test\`, \`match\` and \`matchAtStart\`, with places counted in bytes of UTF-8`, linkifyCases);
write("links-urls.json", `mdurl ${mdurl.version} and punycode.js ${punycode.version} through \`validateLink\`, \`normalizeLink\` and \`normalizeLinkText\` of ${versions}`, wellFormedUrls);
write("links-punycode.json", `punycode.js ${punycode.version}: \`toASCII\` and \`toUnicode\`, null where it throws`, punycodeCases);
write("links-unicode.json", `uc.micro ${ucmicro.version}: each class as ranges of code points, both ends inside`, [], classes);
console.log(`left out: ${split} texts whose address ends inside a character, ${unpaired} answers with half of a pair`);

// ---------------------------------------------------------------------------------------------
if (process.argv.includes("--tables")) {
  const table = (name, ranges, about) => {
    const cells = ranges.map(([from, to]) => `(0x${from.toString(16).toUpperCase()}, 0x${to.toString(16).toUpperCase()})`);
    const lines = [];
    let line = "   ";
    for (const cell of cells) {
      if (line.length + cell.length + 2 > 130) {
        lines.push(line);
        line = "   ";
      }
      line += ` ${cell},`;
    }
    lines.push(line);
    return `/// ${about}\n#[rustfmt::skip]\nconst ${name}: &[(u32, u32)] = &[\n${lines.join("\n")}\n];\n`;
  };
  const rust = `//! The classes of Unicode that markdown-it and linkify-it ask about: punctuation, symbols,
//! separators and controls, as the package uc.micro ${ucmicro.version} lists them. The Unicode tables of Rust
//! are of another version of Unicode, and one character of difference changes where an
//! emphasis opens or an address ends, so the lists of the package are kept here.
//!
//! **Generated** by \`node tools/fixtures/links.mjs --tables\`. Do not edit: run it again. A
//! test reads \`fixtures/markdown/links-unicode.json\` and fails when this file and the package
//! differ.

${table("P", classes.P, "Punctuation, the general category P.")}
${table("S", classes.S, "Symbols, the general category S.")}
${table("Z", classes.Z, "Separators, the general category Z.")}
${table("CC", classes.Cc, "Controls, the general category Cc.")}
/// Whether a character is inside one of the ranges of a class, which are in order.
fn within(ranges: &[(u32, u32)], character: char) -> bool {
    let point = u32::from(character);
    let after = ranges.partition_point(|&(_, last)| last < point);
    ranges.get(after).is_some_and(|&(first, _)| first <= point)
}

/// Whether a character is punctuation: \`P\` of uc.micro.
pub(crate) fn is_p(character: char) -> bool {
    within(P, character)
}

/// Whether a character is a symbol: \`S\` of uc.micro.
pub(crate) fn is_s(character: char) -> bool {
    within(S, character)
}

/// Whether a character is a separator, a space for one: \`Z\` of uc.micro.
pub(crate) fn is_z(character: char) -> bool {
    within(Z, character)
}

/// Whether a character is a control: \`Cc\` of uc.micro.
pub(crate) fn is_cc(character: char) -> bool {
    within(CC, character)
}

#[cfg(test)]
mod tests {
    use super::{CC, P, S, Z, is_cc, is_p, is_s, is_z};

    /// The ranges of a class as the package gives them, from the fixture.
    fn ranges(class: &str) -> Vec<(u32, u32)> {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/markdown/links-unicode.json");
        let fixture: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let pairs = fixture[class].as_array().unwrap();
        let number = |value: &serde_json::Value| u32::try_from(value.as_u64().unwrap()).unwrap();
        pairs.iter().map(|pair| (number(&pair[0]), number(&pair[1]))).collect()
    }

    #[test]
    fn the_tables_are_those_of_the_package() {
        for (name, table) in [("P", P), ("S", S), ("Z", Z), ("Cc", CC)] {
            assert_eq!(table, ranges(name).as_slice(), "the class {name}");
        }
    }

    #[test]
    fn a_character_is_found_in_its_class() {
        assert!(is_p('!') && is_p('_') && is_p('\\u{2014}') && is_p('\\u{10100}') && !is_p('a') && !is_p('$'));
        assert!(is_s('$') && is_s('+') && is_s('\\u{20ac}') && !is_s('!') && !is_s('a'));
        assert!(is_z(' ') && is_z('\\u{a0}') && is_z('\\u{3000}') && !is_z('\\t') && !is_z('a'));
        assert!(is_cc('\\0') && is_cc('\\n') && is_cc('\\u{9f}') && !is_cc(' ') && !is_cc('\\u{a0}'));
    }

    #[test]
    fn every_range_is_in_order_and_apart() {
        for table in [P, S, Z, CC] {
            assert!(table.iter().all(|&(first, last)| first <= last));
            assert!(table.windows(2).all(|pair| pair[0].1 + 1 < pair[1].0));
        }
    }
}
`;
  const file = join(root, "crates/server/src/markdown/unicode.rs");
  writeFileSync(file, rust);
  console.log(`unicode.rs: ${Object.entries(classes).map(([name, ranges]) => `${name} ${ranges.length} ranges`).join(", ")}`);
}
