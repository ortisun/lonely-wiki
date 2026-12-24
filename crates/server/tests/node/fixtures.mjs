// Writes the fixtures of crates/server/tests/node: what the Node server answers for the same
// input, so that a test of the Rust server compares with it and not with what someone thought
// the TypeScript does. Run it again when the TypeScript of a module changes:
//
//   node crates/server/tests/node/fixtures.mjs
//
// It asks no network: each module gets a `fetch` of its own.
import { writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";

const here = import.meta.dirname;
const server = resolve(here, "../../../../apps/server");
const from = (file) => import(join(server, "src", file));
// A text that JavaScript cut in the middle of a character outside the basic plane holds half of
// that character. No text of Rust holds a half, and its reader of JSON refuses one, so a fixture
// has U+FFFD in its place, which is what the Rust server writes there
// (docs/server-in-rust.md, "Where the two servers differ today").
const whole = (value) =>
  typeof value === "string" ? value.toWellFormed()
    : Array.isArray(value) ? value.map(whole)
      : value && typeof value === "object" ? Object.fromEntries(Object.entries(value).map(([key, one]) => [key, whole(one)]))
        : value;
const write = (name, value) => writeFileSync(join(here, name), `${JSON.stringify(whole(value), null, 2)}\n`);

// sources.json: works as Crossref could send them, and the papers that the wiki reads in them.
{
  const { Sources } = await from("sources.ts");
  const paper = {
    DOI: "10.1000/Example.42", type: "journal-article", title: ["Card payments &amp; the <i>cost</i> of settlement"],
    author: [{ given: "Ana", family: "Lima" }, { family: "Reis", given: "Bia C." }, { name: "The Payments Group" }],
    issued: { "date-parts": [[2021, 3, 9]] }, "container-title": ["Journal of Payments"],
  };
  const items = [
    paper,
    { ...paper, title: [] }, { ...paper, DOI: "javascript:alert(1)" }, { ...paper, DOI: undefined }, "words", null, 5, [paper],
    { DOI: "10.1000/b", title: ["Only a title [and](http://evil.test) a ]] mark"] },
    { DOI: "  10.12345/ü[x]^{y}%25#?a=1&b;c,d  ", title: ["  A   title\twith\nlines &lt;b&gt; &quot;quoted&quot; &#39;single&apos; `code` a|b c\\d <unclosed  "], type: 5 },
    { DOI: "10.1000/c d", title: ["A space in the identifier"] },
    { DOI: "10.123/short", title: ["Three digits are too few"] },
    { DOI: "10.1234567890/long", title: ["Ten digits are too many"] },
    { DOI: "10.1000/\"q\"", title: ["A quote in the identifier"] },
    { DOI: "10.1000/year-text", title: "Not a list", author: "nobody" },
    { DOI: "10.1000/years-1", title: ["Year as text"], issued: { "date-parts": [["1999"]] } },
    { DOI: "10.1000/years-2", title: ["Year with a fraction"], issued: { "date-parts": [[1999.5]] } },
    { DOI: "10.1000/years-3", title: ["Year zero"], issued: { "date-parts": [[0]] } },
    { DOI: "10.1000/years-4", title: ["Year 3000"], issued: { "date-parts": [[3000]] } },
    { DOI: "10.1000/years-5", title: ["Year 2999"], issued: { "date-parts": [[2999, 12]] } },
    { DOI: "10.1000/years-6", title: ["Year null"], issued: { "date-parts": [[null]] } },
    { DOI: "10.1000/years-7", title: ["Year true"], issued: { "date-parts": [[true]] } },
    { DOI: "10.1000/years-8", title: ["Year in a list"], issued: { "date-parts": [[[2001]]] } },
    { DOI: "10.1000/years-9", title: ["Parts that are not a list"], issued: { "date-parts": 2001 } },
    { DOI: "10.1000/years-10", title: ["Issued that is a text"], issued: "2001" },
    { DOI: "10.1000/years-11", title: ["Issued that is null"], issued: null },
    { DOI: "10.1000/years-12", title: ["Year as spaced text"], issued: { "date-parts": [[" 2005 "]] } },
    { DOI: "10.1000/years-13", title: ["Year as hexadecimal text"], issued: { "date-parts": [["0x7d1"]] } },
    { DOI: "10.1000/years-14", title: ["Year as empty text"], issued: { "date-parts": [[""]] } },
    { DOI: "10.1000/years-15", title: ["Year negative"], issued: { "date-parts": [[-5]] } },
    { DOI: "10.1000/years-16", title: ["Year as exponent"], issued: { "date-parts": [[2e3]] } },
    { DOI: "10.1000/authors", title: ["Many authors"], author: [
      ...Array.from({ length: 19 }, (_, index) => ({ given: `G${index}`, family: `F${index}` })),
      { given: "  <b>Twentieth</b> ", family: "" }, { given: "Twenty-first", family: "Left out" },
    ] },
    { DOI: "10.1000/authors-2", title: ["Odd authors"], author: [null, "text", 5, {}, { given: 5, family: ["x"] }, { family: "Only family" }, { given: "Only given" }, { name: "  A   group  " }, { given: "", family: "", name: "" }, { given: "g".repeat(100), family: "f".repeat(100) }, { name: "n".repeat(200) }] },
    { DOI: "10.1000/long", title: [`${"long ".repeat(70)}😀😀😀`], "container-title": [`${"c".repeat(199)}😀`], type: `${"t".repeat(39)}😀` },
    { DOI: "10.1000/where", title: ["Where"], "container-title": "Not a list" },
    { DOI: "10.1000/where-2", title: ["Where"], "container-title": [["nested"]] },
    { DOI: "10.1000/entities", title: ["&amp;lt;b&amp;gt; &amp;amp; < 3 > 2 <<a>> &#x27; &nbsp;"] },
    { DOI: "10.1000/only-tags", title: ["<i></i>"] },
    { DOI: 10.1, title: ["The identifier is a number"] },
    { DOI: "10.1000/ｆｕｌｌ　ｗｉｄｔｈ", title: ["An ideographic space in the identifier"] },
    { DOI: "10.1000/<x>", title: ["Marks in the identifier"] },
  ];
  const found = await new Sources({ fetch: async () => new Response(JSON.stringify({ status: "ok", message: { items } })) }).search("x y");
  // What is asked for some words: the address, or null when nothing is asked.
  const asked = [];
  for (const [words, most] of [["  card settlement   cost ", undefined], ["   ", undefined], ["a", 0], ["a", 1], ["a", 20], ["a", 21], ["a", 7], ["ação & reação = 100% + more?", 5], [`${"word ".repeat(200)}`, 5], [`${"😀".repeat(151)}`, 5], [`${"x".repeat(299)} y z`, 5], [`x${"😀".repeat(150)}`, 5], ["\u00a0\ufeffa\u2003b\u2028", 5]]) {
    let url = null;
    await new Sources({ fetch: async (input) => { url = String(input); return new Response(JSON.stringify({ message: { items: [] } })); } }).search(words, most);
    asked.push({ words, most: most ?? null, url });
  }
  // What the wiki says of an answer that is not a list of works.
  const refused = [];
  for (const [status, body] of [[200, "<html>"], [200, "null"], [200, "5"], [200, "{}"], [200, '{"message":null}'], [200, '{"message":"x"}'], [200, '{"message":{"items":{}}}'], [200, '{"message":{"items":"x"}}'], [200, '{"message":[]}'], [503, '{"message":{"items":[]}}'], [404, ""], [301, ""], [200, '\ufeff{"message":{"items":[]}}'], [204, ""]]) {
    const result = await new Sources({ fetch: async () => new Response(status === 204 ? null : body, { status }) }).search("x y").then((works) => ({ works }), (error) => ({ status: error.status, message: error.message }));
    refused.push({ status, body, result });
  }
  write("sources.json", { items, found, asked, refused });
}

// store.json: what `s3()` of store.ts, which signs with aws4fetch, sends for a write and a
// reading at a fixed moment, and the bytes that Node reads in a text of base64.
{
  const { s3 } = await from("store.ts");
  const moment = "2026-12-24T12:34:56.789Z";
  const RealDate = Date;
  const realFetch = globalThis.fetch;
  const key = `sha256/2d/${"2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881"}`;
  const buckets = [
    { url: "https://account.r2.cloudflarestorage.com/wiki", region: "auto", keyId: "key-of-the-wiki", secret: "hush" },
    { url: "https://wiki.s3.eu-west-1.amazonaws.com", region: "eu-west-1", keyId: "AKIAIOSFODNN7EXAMPLE", secret: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY" },
    { url: "http://127.0.0.1:9000/wiki/files///", region: "us-east-1", keyId: "minio", secret: "minio secret with spaces" },
    { url: "https://S3.Example.com:8443/My Bucket/a+b/ç(1)*!'~", region: "auto", keyId: "k/e=y", secret: "s€cret" },
    { url: "https://s3.example.com:443/bucket//double", region: "auto", keyId: "k", secret: "s" },
    { url: "https://s3.example.com/a%ZZb/c%2Fd/e%20f", region: "auto", keyId: "k", secret: "s" },
    { url: "https://s3.example.com/bucket?versionId=1&b=2&a=b&a=c&=x&z&sp=a+b%20c&m=!'()*", region: "auto", keyId: "k", secret: "s" },
    { url: "http://[::1]:9000/wiki", region: "auto", keyId: "k", secret: "s" },
  ];
  const signed = [];
  globalThis.Date = class extends RealDate {
    constructor(...given) {
      super(...(given.length ? given : [moment]));
    }
  };
  try {
    for (const options of buckets) {
      const calls = [];
      globalThis.fetch = async (request) => {
        calls.push({ method: request.method, url: request.url, headers: Object.fromEntries(request.headers) });
        return new Response(request.method === "PUT" ? "" : "x", { status: 200 });
      };
      const store = s3(options);
      await store.put(key, Buffer.from("x"));
      await store.get(key);
      signed.push({ options, name: store.name, calls });
    }
  } finally {
    globalThis.Date = RealDate;
    globalThis.fetch = realFetch;
  }
  const texts = [
    "aGVsbG8=", "aGVsbG8", "aGV sbG8\n", "aGVs=bG8=", "_-8", "a", "", "====", "aGVsbG8===", "aGVsbG8=x", "$$aGVs$$bG8$$", "çã😀aGVsbG8", "/+/+", "_-_-", "AA", "AAA", "AAAA", "AAAAA", "//8=", "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==",
  ];
  const base64 = texts.map((text) => ({ text, hex: Buffer.from(text, "base64").toString("hex") }));
  write("store.json", { moment, key, signed, base64 });
}
