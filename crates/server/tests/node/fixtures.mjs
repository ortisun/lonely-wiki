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

// meaning.json: the passages that `split` of meaning.ts cuts, and what `Meaning` asks a model,
// keeps in the database and answers to a question, for some documents that `wiki` published in
// a database of its own (PGlite, inside this process). The model is a `fetch` that knows three
// subjects, as the one of meaning.test.ts: it counts the words of each subject in a text.
{
  const { Meaning, split } = await from("meaning.ts");
  const { openDb } = await from("db.ts");
  const { Principals } = await from("principals.ts");
  const { Stories } = await from("stories.ts");
  const { Wiki } = await from("wiki.ts");
  const { createHash } = await import("node:crypto");
  const { mkdtempSync } = await import("node:fs");
  const { tmpdir } = await import("node:os");
  const sha = (text) => createHash("sha256").update(text).digest("hex");

  // A text is written here in parts, so that this file and the fixture stay small: a part is
  // some letters, or some letters and how many times they repeat. A passage is kept as its
  // length, the start of the fingerprint of its bytes and its first letters.
  const whole16 = (text) => text.toWellFormed();
  const words = Array.from({ length: 900 }, (_, index) => `w${index}`);
  const recipes = [
    [""], ["  \n\n "], ["one"], ["one\n\ntwo"], ["one\n \t\n\n\ntwo\n\u00a0\nthree"], ["one\r\n\r\ntwo"], ["a\nb\nc"], ["one\n\n\n\n\ntwo\n\n"], ["\n\none"],
    [words.slice(0, 100).join(" "), "\n\n", words.slice(100, 200).join(" "), "\n\n", words.slice(200).join(" ")],
    [["x", 3000]], [["x", 700], " ", ["y", 700], " ", ["z", 100]], [["x", 500], " ", ["y", 900]],
    [["line ", 150], "\n", ["other ", 150], "\n\nshort"], [["a ", 599], "b\n\ncc"], [["a", 1199], "\n\nb"], [["a", 1200], "\n\nb"],
    [["😀", 700]], ["x", ["😀", 700]], [["é ", 900]], [["word ", 239], "12345 tail"], [" ", ["lead ", 300]], [["a", 1200], " ", ["b", 10]],
    [["a", 601], " ", ["b", 1000]], [["a", 600], " ", ["b", 1000]], ["tab\tsep\n\n", ["t\t", 700]], [["p\n", 800]], [["q \n\n", 500]],
  ];
  const expandParts = (parts) => parts.map((part) => (typeof part === "string" ? part : part[0].repeat(part[1]))).join("");
  const passages = recipes.map((parts) => ({
    parts,
    passages: split(expandParts(parts)).map((one) => ({ length: one.length, sha: sha(whole16(one)).slice(0, 16), start: whole16(one.slice(0, 40)) })),
  }));

  const SUBJECTS = [/money|payment|refund|cash/gi, /cat|dog|animal|pet/gi, /rain|sun|weather/gi];
  const realFetch = globalThis.fetch;
  let asked = [];
  let answer = null;
  globalThis.fetch = async (url, init) => {
    const { model, input } = JSON.parse(init.body);
    asked.push({ url: String(url), method: init.method, redirect: init.redirect, headers: init.headers, model, texts: input.length, first: input[0].slice(0, 80), body: sha(init.body), length: init.body.length });
    if (answer) return answer(input);
    const data = input.map((text, index) => ({ index, embedding: [...SUBJECTS.map((one) => (text.match(one) ?? []).length), 0.1] }));
    return new Response(JSON.stringify({ data: data.reverse() }), { headers: { "content-type": "application/json" } });
  };
  const realError = console.error;
  console.error = () => {};
  try {
    const open = async () => {
      const db = await openDb({});
      const wiki = new Wiki(db, new Stories({ cache: mkdtempSync(join(tmpdir(), "lw-fixture-")) }));
      const owner = (await new Principals(db).create({ name: "Ana", kind: "person", role: "owner" })).principal;
      const publish = (...edits) => wiki.submit(owner, { message: "x", publish: true, edits });
      return { db, wiki, publish };
    };
    const expand = (one) => one.content ?? Array.from({ length: one.count }, (_, n) => one.paragraph.replaceAll("{n}", String(n))).join("\n\n");
    const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    const documents = [
      { path: "money/Refunds.md", content: "---\ntags: [money, rules]\n---\n# Refunds\n\nThe cash goes back to the card. A refund of a payment takes   three\ndays.\n\nSee [[Dogs]]." },
      { path: "pets/Dogs.md", content: "# Dogs\n\nA pet. A dog is an animal, and a cat is one too." },
      { path: "Weather.md", content: `# Weather\n\n${"The rain comes after the sun and the weather turns again and again. ".repeat(8)}\n\nA cat watches the rain.` },
      { path: "Empty.md", content: "" },
      { path: "notes/Mixed.md", content: "# Mixed\n\nMoney for the pet when the weather is bad: cash, cash, a dog." },
      { path: "pictures/dot.png", content: PIXEL },
      { path: "files/notes.txt", content: Buffer.from("A refund in a text file about money.").toString("base64") },
      { path: "Long.md", paragraph: `Paragraph {n} of a long page. ${"filler ".repeat(88)}end`, count: 205 },
      { path: "Unbroken.md", content: `# Unbroken\n\n${"payment".repeat(40)}` },
      { path: "closed/Secret.md", content: "# Secret\n\nMoney money money payment refund cash." },
      { path: "Solid.md", content: `${"rain".repeat(75)}` },
    ];
    const { db, wiki, publish } = await open();
    for (const one of documents) await publish({ action: "write", path: one.path, content: expand(one) });
    const meaning = new Meaning(db, { url: "http://model.test/v1//", model: "m", key: "k-of-the-model" });
    // Each passage that the database holds, in one line: the path of its document, the revision,
    // the model, the length of the text, the start of its fingerprint, and the vector.
    const kept = async () => (await db.query(
      "select d.path, p.revision_id as revision, p.model, p.text, p.vector from passages p join documents d on d.id = p.document_id order by p.id",
    )).map((row) => [row.path, row.revision, row.model, row.text.length, sha(row.text).slice(0, 16), Buffer.from(row.vector).toString("hex")].join("|"));
    const steps = [];
    const step = async (name) => {
      asked = [];
      await meaning.sync();
      steps.push({ name, problem: meaning.problem, asked, kept: await kept() });
    };
    await step("first");
    await step("again");
    const dogs = await wiki.read("pets/Dogs.md");
    await publish({ action: "write", path: "pets/Dogs.md", content: "# Dogs\n\nNow about the sun and the weather.", base_revision: dogs.revision });
    const empty = await wiki.read("Empty.md");
    await publish({ action: "delete", path: "Empty.md", base_revision: empty.revision });
    await step("after a change and a deletion");

    const questions = [
      ["payment", 10, []], ["animal", 10, []], ["rain", 3, []], ["payment", 1, ["money/"]], ["cash and a dog in the rain", 10, ["closed/", "pets/dogs.md"]],
      ["tag:money payment", 10, []], ["payment tag:money tag:rules", 2, []], ["tag:money", 10, []], ["   ", 10, []], ["xtag:money cat", 10, []], ["nothing known", 2, []],
      ["refund", 0, []], ["refund", 10, [""]],
    ];
    const found = [];
    for (const [question, limit, hidden] of questions) {
      asked = [];
      found.push({ question, limit, hidden, found: await meaning.search(question, limit, hidden), asked });
    }
    asked = [];

    // What the wiki says of a model that answers something else.
    const shapes = [
      [200, "<html>"], [200, ""], [200, "{}"], [200, "null"], [200, "5"], [200, '"text"'], [200, "[]"], [200, '{"data":null}'], [200, '{"data":[]}'], [200, '{"data":{}}'], [200, '{"data":5}'], [200, '{"data":""}'], [200, '{"data":"ab"}'], [200, '{"data":[5]}'], [200, '{"data":[[]]}'],
      [200, '{"data":[{"index":0,"embedding":[1,2]},{"index":1,"embedding":[3]}]}'], [200, '{"data":[null]}'], [200, '{"data":[{}]}'], [200, '{"data":[{"embedding":null}]}'], [200, '{"data":[{"embedding":5}]}'],
      [200, '{"data":[{"embedding":{}}]}'], [200, '{"data":[{"embedding":"12"}]}'], [200, '{"data":[{"embedding":[]}]}'], [200, '{"data":[{"embedding":[0,0]}]}'], [200, '{"data":[{"embedding":["1",null,true,"x",1e40,[2]]}]}'], [200, '{"data":[{"embedding":["1",null,true,"0x10"]}]}'], [200, '{"data":[{"embedding":[1e40,0,0,0]}]}'], [200, '{"data":[{"embedding":[0,0,0,0]}]}'],
      [200, '{"data":[{"index":1,"embedding":[1,0,0,0]},{"index":0,"embedding":[0,0,1,0]}]}'], [200, '\ufeff{"data":[{"embedding":[0,1,0,0]}]}'],
      [500, "no memory"], [404, `${"long ".repeat(100)}`], [401, '{"error":"wrong key"}'], [429, ""], [204, ""], [301, ""],
    ];
    const refused = [];
    for (const [status, body] of shapes) {
      answer = () => new Response(status === 204 ? null : body, { status });
      refused.push({ status, body, result: await meaning.search("payment", 5).then((close) => ({ found: close }), (error) => ({ status: error.status ?? null, name: error.name, message: error.message })) });
    }
    const failures = [];
    for (const [name, error] of [
      ["refused", () => new TypeError("fetch failed", { cause: new Error("connect ECONNREFUSED 127.0.0.1:1") })],
      ["redirect", () => new TypeError("fetch failed", { cause: new Error("unexpected redirect") })],
      ["timeout", () => new DOMException("The operation was aborted due to timeout", "TimeoutError")],
      ["no cause", () => new TypeError("fetch failed")],
    ]) {
      answer = () => { throw error(); };
      failures.push({ name, result: await meaning.search("payment", 5).then(() => null, (thrown) => ({ status: thrown.status ?? null, message: thrown.message })) });
    }
    // A model that fails: the reading stops after three documents one after the other.
    answer = () => new Response("no memory", { status: 500 });
    const other = new Meaning(db, { url: "http://model.test/v1", model: "another" });
    asked = [];
    await other.sync();
    const broken = { problem: other.problem, asked: asked.length, kept: (await kept()).length };
    answer = null;
    await db.close();

    // The word that some models want before each text.
    const prefixes = [];
    {
      const { db, publish } = await open();
      await publish({ action: "write", path: "a.md", content: "# Refunds\n\nThe cash." });
      for (const model of ["m", "nomic-embed-text", "Nomic-Embed-Text-v1.5", "intfloat/multilingual-e5-large", "E5-base", "my-e5-model", "be5-x", "e5", "x/e5-small:latest", "nomic-embed-e5-"]) {
        const one = new Meaning(db, { url: "http://model.test/v1", model });
        asked = [];
        await one.sync();
        await one.search("payment", 1);
        prefixes.push({ model, passage: asked[0].first, question: asked.at(-1).first, key: asked[0].headers.authorization ?? null });
      }
      await db.close();
    }
    write("meaning.json", { passages, documents, steps, found, refused, failures, broken, prefixes });
  } finally {
    globalThis.fetch = realFetch;
    console.error = realError;
  }
}
