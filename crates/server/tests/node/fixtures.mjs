// Writes the fixtures of crates/server/tests/node: what the Node server answers for the same
// input, so that a test of the Rust server compares with it and not with what someone thought
// the TypeScript does. Run it again when the TypeScript of a module changes:
//
//   node crates/server/tests/node/fixtures.mjs
//
// It asks no network: each module gets a `fetch` of its own. sources.json, store.json and
// meaning.json come out the same at each run. oidc.json does not: its keys are made at each
// run and thrown away, so its tokens change, and what jose says of each one does not.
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

// oidc.json: tokens of an identity provider, signed here with keys that are made and thrown
// away, the public keys that verify them, and what `jwtVerify` of jose says of each one with
// the options that oidc.ts gives it, at one fixed moment. The private keys are not kept.
{
  const jose = await import(createRequire(join(server, "package.json")).resolve("jose"));
  const { generateKeyPairSync, sign: signWith, createPublicKey } = await import("node:crypto");
  const now = 1798115696;
  const issuer = "https://id.test";
  const audience = "wiki";
  const b64u = (input) => Buffer.from(input).toString("base64url");
  const SIGNING = {
    RS256: { name: "RSASSA-PKCS1-v1_5" }, RS384: { name: "RSASSA-PKCS1-v1_5" }, RS512: { name: "RSASSA-PKCS1-v1_5" },
    PS256: { name: "RSA-PSS", saltLength: 32 }, PS384: { name: "RSA-PSS", saltLength: 48 }, PS512: { name: "RSA-PSS", saltLength: 64 },
    ES256: { name: "ECDSA", hash: "SHA-256" }, ES384: { name: "ECDSA", hash: "SHA-384" }, ES512: { name: "ECDSA", hash: "SHA-512" },
    EdDSA: { name: "Ed25519" }, Ed25519: { name: "Ed25519" }, "ML-DSA-44": { name: "ML-DSA-44" }, "ML-DSA-65": { name: "ML-DSA-65" }, "ML-DSA-87": { name: "ML-DSA-87" },
  };
  const keys = {};
  for (const alg of Object.keys(SIGNING).filter((alg) => alg !== "Ed25519")) {
    const { publicKey, privateKey } = await jose.generateKeyPair(alg, { extractable: true });
    keys[alg] = { privateKey, jwk: await jose.exportJWK(publicKey), whole: await jose.exportJWK(privateKey) };
  }
  keys.Ed25519 = keys.EdDSA;
  const other = await jose.generateKeyPair("RS256", { extractable: true });
  const otherJwk = await jose.exportJWK(other.publicKey);
  /** A token with these segments, signed as they are written. */
  const signed = async (alg, header, payload, key = keys[alg].privateKey) =>
    `${header}.${payload}.${b64u(new Uint8Array(await crypto.subtle.sign(SIGNING[alg], key, Buffer.from(`${header}.${payload}`))))}`;
  const claims = { iss: issuer, aud: audience, sub: "1", iat: now - 10, exp: now + 300, nonce: "n", email: "eva@example.com", email_verified: true, name: "Eva" };
  const token = (alg, payload = claims, header = {}, key) => signed(alg, b64u(JSON.stringify({ alg, ...header })), b64u(typeof payload === "string" ? payload : JSON.stringify(payload)), key);

  const sets = {};
  const cases = [];
  const add = (name, set, token) => cases.push({ name, set, token });
  const set = (name, ...jwks) => { sets[name] = { keys: jwks }; return name; };
  for (const alg of Object.keys(SIGNING)) {
    set(alg, keys[alg].jwk);
    add(`a token signed with ${alg}`, alg, await token(alg));
  }
  const rs = "RS256";
  // The claims.
  for (const [name, changes] of [
    ["an audience that is a list with the wiki", { aud: ["other", "wiki"] }], ["an audience that is a list with other things and the wiki", { aud: [5, null, "wiki"] }],
    ["an audience that is another", { aud: "other" }], ["an audience that is a list without the wiki", { aud: ["other"] }], ["an audience that is a number", { aud: 5 }], ["no audience", { aud: undefined }], ["an empty list of audiences", { aud: [] }],
    ["another issuer", { iss: "https://elsewhere.test" }], ["the issuer with a slash at the end", { iss: `${issuer}/` }], ["the issuer in a list", { iss: [issuer] }], ["no issuer", { iss: undefined }], ["an issuer that is null", { iss: null }],
    ["no subject", { sub: undefined }], ["a subject that is null", { sub: null }], ["a subject that is a number", { sub: 7 }], ["an empty subject", { sub: "" }],
    ["no moment of issue", { iat: undefined }], ["a moment of issue that is a text", { iat: String(now) }], ["a moment of issue that is null", { iat: null }], ["a moment of issue in the future", { iat: now + 5000 }], ["a moment of issue with a fraction", { iat: now + 0.5 }],
    ["no end", { exp: undefined }], ["an end that is a text", { exp: String(now + 300) }], ["an end that is null", { exp: null }],
    ["an end 29 seconds ago", { exp: now - 29 }], ["an end 30 seconds ago", { exp: now - 30 }], ["an end 31 seconds ago", { exp: now - 31 }], ["an end 29.5 seconds ago", { exp: now - 29.5 }], ["an end 30.5 seconds ago", { exp: now - 30.5 }], ["an end at zero", { exp: 0 }], ["an end before 1970", { exp: -5 }],
    ["a start in 30 seconds", { nbf: now + 30 }], ["a start in 31 seconds", { nbf: now + 31 }], ["a start in 30.5 seconds", { nbf: now + 30.5 }], ["a start that is a text", { nbf: "soon" }], ["a start that is null", { nbf: null }], ["a start in the past", { nbf: now - 100 }],
    ["an end that is true", { exp: true }], ["a very large end", { exp: 1e300 }],
  ]) add(name, rs, await token(rs, { ...claims, ...changes }));
  add("claims that are a list", rs, await token(rs, "[1]"));
  add("claims that are a text", rs, await token(rs, '"text"'));
  add("claims that are null", rs, await token(rs, "null"));
  add("claims that are not JSON", rs, await token(rs, "{"));
  add("claims that are empty", rs, await token(rs, ""));
  add("claims that are not UTF-8", rs, await signed(rs, b64u(JSON.stringify({ alg: rs })), b64u(Buffer.from([0x7b, 0x22, 0xff, 0x22, 0x7d]))));
  add("claims with a byte order mark", rs, await token(rs, `\ufeff${JSON.stringify(claims)}`));
  add("claims with spaces around", rs, await token(rs, ` \n${JSON.stringify(claims)}\n `));
  add("claims where a name is written twice", rs, await token(rs, `{"sub":"first",${JSON.stringify({ ...claims, sub: "second" }).slice(1)}`));
  add("claims with letters of other languages", rs, await token(rs, { ...claims, name: "Zoë 张伟 😀" }));
  // The header.
  for (const [name, header] of [
    ["a type in the header", { typ: "JWT" }], ["another type in the header", { typ: "at+jwt" }], ["a critical b64 that is true", { crit: ["b64"], b64: true }], ["a critical b64 that is false", { crit: ["b64"], b64: false }],
    ["a critical b64 that is absent", { crit: ["b64"] }], ["a critical b64 that is a text", { crit: ["b64"], b64: "true" }], ["a b64 that is false and not critical", { b64: false }], ["a critical name that jose does not know", { crit: ["exp"], exp: 1 }],
    ["an empty list of critical names", { crit: [] }], ["critical names that are a text", { crit: "b64", b64: true }], ["a critical name that is empty", { crit: [""], b64: true }], ["a critical b64 twice", { crit: ["b64", "b64"], b64: true }],
    ["a key in the header", { jwk: keys.RS256.jwk }], ["an address of keys in the header", { jku: "https://elsewhere.test/keys" }],
  ]) add(name, rs, await token(rs, claims, header));
  const segments = async (header, payload = b64u(JSON.stringify(claims))) => signed(rs, header, payload);
  add("a header that is a list", rs, await segments(b64u("[]")));
  add("a header that is not JSON", rs, await segments(b64u("{")));
  add("a header that is null", rs, await segments(b64u("null")));
  add("a header with a byte order mark", rs, await segments(b64u(`\ufeff${JSON.stringify({ alg: rs })}`)));
  add("a header with padding", rs, await segments(`${b64u(JSON.stringify({ alg: rs, p: 1 }))}=`.replace(/=+$/, "") + "=".repeat((4 - (b64u(JSON.stringify({ alg: rs, p: 1 })).length % 4)) % 4)));
  add("a header with wrong padding", rs, await segments(`${b64u(JSON.stringify({ alg: rs }))}=`));
  add("a header with a space inside", rs, await segments(b64u(JSON.stringify({ alg: rs })).replace(/^(.{5})/, "$1 ")));
  add("a header in the other alphabet of base64", rs, await segments(Buffer.from(JSON.stringify({ alg: rs, x: "???>>>" })).toString("base64").replace(/=+$/, "")));
  add("claims with a line break inside", rs, await segments(b64u(JSON.stringify({ alg: rs })), b64u(JSON.stringify(claims)).replace(/^(.{9})/, "$1\n")));
  add("claims with padding", rs, await segments(b64u(JSON.stringify({ alg: rs })), Buffer.from(JSON.stringify({ ...claims, pad: "x" })).toString("base64url") + "=".repeat((4 - (Buffer.from(JSON.stringify({ ...claims, pad: "x" })).toString("base64url").length % 4)) % 4)));
  add("claims with a letter that is not of base64", rs, await segments(b64u(JSON.stringify({ alg: rs })), `${b64u(JSON.stringify(claims))}!`));
  add("claims with a letter outside ASCII", rs, await segments(b64u(JSON.stringify({ alg: rs })), `${b64u(JSON.stringify(claims))}é`).catch(() => `${b64u(JSON.stringify({ alg: rs }))}.${b64u(JSON.stringify(claims))}é.AAAA`));
  for (const [name, header] of [["no algorithm", {}], ["an empty algorithm", { alg: "" }], ["an algorithm that is a number", { alg: 5 }], ["an algorithm that nobody knows", { alg: "XS256" }], ["the algorithm none", { alg: "none" }], ["the algorithm RS256 in small letters", { alg: "rs256" }]]) {
    add(name, rs, await segments(b64u(JSON.stringify(header))));
  }
  const good = await token(rs);
  const [head, body, mark] = good.split(".");
  add("no signature", rs, `${b64u(JSON.stringify({ alg: "none" }))}.${body}.`);
  add("an empty signature", rs, `${head}.${body}.`);
  add("two parts", rs, `${head}.${body}`);
  add("four parts", rs, `${good}.x`);
  add("an empty token", rs, "");
  add("only dots", rs, "..");
  add("claims that were changed after the signature", rs, `${head}.${b64u(JSON.stringify({ ...claims, sub: "2" }))}.${mark}`);
  add("a signature that was changed", rs, `${head}.${body}.${mark.slice(0, -2)}${mark.at(-2) === "A" ? "B" : "A"}${mark.at(-1)}`);
  add("a signature that is cut", rs, `${head}.${body}.${mark.slice(0, -8)}`);
  add("a signature with padding", rs, `${good}==`.replace(/=+$/, "") + "=".repeat((4 - (mark.length % 4)) % 4));
  add("a signature with a space at its end", rs, `${good} `);
  add("a signature of another key", rs, await token(rs, claims, {}, other.privateKey));
  // A secret made of the public key, which a careless reader takes for the key of an HMAC.
  {
    const header = b64u(JSON.stringify({ alg: "HS256" }));
    const pem = createPublicKey({ key: keys.RS256.jwk, format: "jwk" }).export({ type: "spki", format: "pem" });
    const { createHmac } = await import("node:crypto");
    add("an HMAC with the public key as its secret", rs, `${header}.${body}.${createHmac("sha256", pem).update(`${header}.${body}`).digest("base64url")}`);
  }
  add("a PKCS1 signature that says it is PSS", rs, `${b64u(JSON.stringify({ alg: "PS256" }))}.${body}.${b64u(new Uint8Array(await crypto.subtle.sign(SIGNING.RS256, keys.RS256.privateKey, Buffer.from(`${b64u(JSON.stringify({ alg: "PS256" }))}.${body}`))))}`);
  add("a PSS signature read with a PKCS1 key", rs, await token("PS256"));
  add("an RS384 signature read with a key of RS256", rs, await token("RS384", claims, {}, keys.RS384.privateKey));
  add("a signature of an elliptic curve read with a set of RSA", rs, await token("ES256"));
  add("a signature of RSA read with a set of an elliptic curve", "ES256", await token(rs));
  add("a signature of P-256 read with a key of P-384", "ES384", await token("ES256"));
  add("a signature of P-384 that says ES256", set("ES384 named ES256", keys.ES384.jwk), await signed("ES384", b64u(JSON.stringify({ alg: "ES256" })), body));
  // An ECDSA signature as OpenSSL writes it (DER), which a token never holds.
  {
    const { privateKey } = generateKeyPairSync("ec", { namedCurve: "P-256" });
    const header = b64u(JSON.stringify({ alg: "ES256" }));
    add("an ECDSA signature in DER", set("P-256 for DER", { ...privateKey.export({ format: "jwk" }), d: undefined }), `${header}.${body}.${signWith("sha256", Buffer.from(`${header}.${body}`), privateKey).toString("base64url")}`);
    add("an ECDSA signature in the form of a token, of the same key", "P-256 for DER", `${header}.${body}.${signWith("sha256", Buffer.from(`${header}.${body}`), { key: privateKey, dsaEncoding: "ieee-p1363" }).toString("base64url")}`);
  }
  // The choice of the key.
  const withKid = (jwk, kid, more = {}) => ({ ...jwk, kid, ...more });
  add("a key named by the token among two", set("two named", withKid(otherJwk, "old"), withKid(keys.RS256.jwk, "new")), await token(rs, claims, { kid: "new" }));
  add("a key named by the token that signs with the other", "two named", await token(rs, claims, { kid: "old" }));
  add("a name of key that the set does not have", "two named", await token(rs, claims, { kid: "gone" }));
  add("no name of key where two keys fit", "two named", await token(rs));
  // The first key of the set is the one that signed: taking the first that fits would believe it.
  add("no name of key where two keys fit and the first signed", set("two named, the signer first", withKid(keys.RS256.jwk, "new"), withKid(otherJwk, "old")), await token(rs));
  add("no name of key where the same key is twice in the set", set("the same key twice", keys.RS256.jwk, keys.RS256.jwk), await token(rs));
  add("a name of key that is a number", set("named 5", withKid(keys.RS256.jwk, "5")), await token(rs, claims, { kid: 5 }));
  add("a name of key where the key has none", rs, await token(rs, claims, { kid: "any" }));
  add("no name of key where the key has one", set("one named", withKid(keys.RS256.jwk, "only")), await token(rs));
  add("an empty name of key where the key has none", rs, await token(rs, claims, { kid: "" }));
  for (const [name, more, alg = rs] of [
    ["a key for signatures", { use: "sig" }], ["a key for encryption", { use: "enc" }], ["a key that verifies", { key_ops: ["verify"] }], ["a key that only signs", { key_ops: ["sign"] }],
    ["a key that verifies, written twice", { key_ops: ["verify", "verify"] }], ["a key that verifies and signs", { key_ops: ["verify", "sign"] }], ["key operations that are a text", { key_ops: "verify" }], ["a key of the algorithm of the token", { alg: rs }],
    ["a key of another algorithm", { alg: "RS384" }], ["a key that says it is extractable in a text", { ext: "yes" }], ["a key that is not extractable", { ext: false }], ["a key with its private part", { d: keys.RS256.whole.d, p: keys.RS256.whole.p, q: keys.RS256.whole.q, dp: keys.RS256.whole.dp, dq: keys.RS256.whole.dq, qi: keys.RS256.whole.qi }],
    ["a key of a type that nobody knows", { kty: "XYZ" }], ["a key without its modulus", { n: undefined }], ["a key without its exponent", { e: undefined }], ["a modulus that is not base64", { n: "***" }],
    ["a modulus with a zero byte before it", { n: b64u(Buffer.concat([Buffer.from([0]), Buffer.from(keys.RS256.jwk.n, "base64url")])) }], ["an exponent with a zero byte before it", { e: b64u(Buffer.from([0, 1, 0, 1])) }],
    ["a modulus with padding", { n: `${keys.RS256.jwk.n}${"=".repeat((4 - (keys.RS256.jwk.n.length % 4)) % 4)}` }], ["a key with a curve that it does not use", { crv: "P-256" }], ["a key with other things in it", { x5c: ["abc"], extra: { a: 1 } }],
  ]) add(name, set(name, { ...keys[alg].jwk, ...more }), await token(alg));
  {
    const small = generateKeyPairSync("rsa", { modulusLength: 1024 });
    const header = b64u(JSON.stringify({ alg: rs }));
    add("a key of RSA with 1024 bits", set("small", small.publicKey.export({ format: "jwk" })), `${header}.${body}.${signWith("sha256", Buffer.from(`${header}.${body}`), small.privateKey).toString("base64url")}`);
  }
  for (const [name, more, alg] of [
    ["a curve that is not the one of the algorithm", { crv: "P-384" }, "ES256"], ["an elliptic key without y", { y: undefined }, "ES256"], ["an Ed25519 key that says Ed448", { crv: "Ed448" }, "EdDSA"], ["an Ed25519 key without a curve", { crv: undefined }, "EdDSA"],
    ["an Ed25519 key that is too short", { x: keys.EdDSA.jwk.x.slice(0, -4) }, "EdDSA"], ["an ML-DSA key without its algorithm", { alg: undefined }, "ML-DSA-65"], ["an ML-DSA key of another set of parameters", { alg: "ML-DSA-44" }, "ML-DSA-65"],
    ["an elliptic key with a private part", { d: keys.ES256.whole.d }, "ES256"],
  ]) add(name, set(name, { ...keys[alg].jwk, ...more }), await token(alg));
  // A coordinate that starts with a zero byte, written without it and with one more.
  {
    let found;
    for (let tries = 0; tries < 20000 && !found; tries++) {
      const pair = generateKeyPairSync("ec", { namedCurve: "P-256" });
      const jwk = pair.publicKey.export({ format: "jwk" });
      if (Buffer.from(jwk.x, "base64url")[0] === 0) found = { pair, jwk };
    }
    if (found) {
      const header = b64u(JSON.stringify({ alg: "ES256" }));
      const one = `${header}.${body}.${signWith("sha256", Buffer.from(`${header}.${body}`), { key: found.pair.privateKey, dsaEncoding: "ieee-p1363" }).toString("base64url")}`;
      const x = Buffer.from(found.jwk.x, "base64url");
      add("an elliptic key whose x starts with a zero byte", set("zero x", found.jwk), one);
      add("an elliptic key whose x is written without its zero byte", set("short x", { ...found.jwk, x: b64u(x.subarray(1)) }), one);
      add("an elliptic key whose x has one more zero byte", set("long x", { ...found.jwk, x: b64u(Buffer.concat([Buffer.from([0]), x])) }), one);
    }
  }
  // Sets that are not sets.
  sets["not a set"] = { keys: "none" };
  sets["a key that is not an object"] = { keys: [keys.RS256.jwk, "text"] };
  sets["no keys"] = { keys: [] };
  sets["a list"] = [keys.RS256.jwk];
  for (const name of ["not a set", "a key that is not an object", "no keys", "a list"]) add(`a set of keys: ${name}`, name, good);

  const { JOSEError } = jose.errors;
  for (const one of cases) {
    try {
      const { payload } = await jose.jwtVerify(one.token, jose.createLocalJWKSet(structuredClone(sets[one.set])), {
        issuer, audience, requiredClaims: ["sub", "exp", "iat"], clockTolerance: 30, currentDate: new Date(now * 1000 + 789),
      });
      one.result = { payload };
    } catch (error) {
      one.result = { refused: error instanceof JOSEError ? error.code : error.name, message: error.message };
    }
  }

  // Where `start` of oidc.ts sends the browser, and what `exchange` asks the provider for a
  // code, for some providers and some installations. What is made by chance at each sign-in is
  // written here as STATE, NONCE and CHALLENGE.
  const { Oidc } = await from("oidc.ts");
  const realFetch = globalThis.fetch;
  const starts = [];
  const exchanges = [];
  const discoveries = [];
  const codes = [];
  try {
    for (const [name, options, found] of [
      ["a plain provider", { issuer: "https://id.test", clientId: "wiki" }, {}],
      ["an issuer with a slash at its end", { issuer: "https://id.test/", clientId: "wiki" }, { issuer: "https://id.test/" }],
      ["an issuer with a path", { issuer: "https://id.test/realms/main/", clientId: "wiki" }, { issuer: "https://id.test/realms/main" }],
      ["an address to sign in that has a question already", { issuer: "https://id.test", clientId: "the wiki & its people" }, { authorization_endpoint: "https://ID.test:443/authorize?tenant=a b&state=old&x=%41%2B+1&state=older&scope=other#part" }],
      ["a client with letters to escape", { issuer: "https://id.test", clientId: "wiki/ção+1", clientSecret: "hush: & é%?" }, {}],
      ["a provider that takes the secret in the form", { issuer: "https://id.test", clientId: "wiki", clientSecret: "hush" }, { token_endpoint_auth_methods_supported: ["client_secret_post"] }],
      ["a provider that takes the secret both ways", { issuer: "https://id.test", clientId: "wiki", clientSecret: "hush" }, { token_endpoint_auth_methods_supported: ["client_secret_post", "client_secret_basic"] }],
      ["a provider with an empty list of ways", { issuer: "https://id.test", clientId: "wiki", clientSecret: "hush" }, { token_endpoint_auth_methods_supported: [] }],
      ["a provider whose ways are null", { issuer: "https://id.test", clientId: "wiki", clientSecret: "hush" }, { token_endpoint_auth_methods_supported: null }],
      ["a wiki without a secret", { issuer: "https://id.test", clientId: "wiki" }, { token_endpoint_auth_methods_supported: ["client_secret_basic"] }],
      ["a wiki with an empty secret", { issuer: "https://id.test", clientId: "wiki", clientSecret: "" }, {}],
    ]) {
      const asked = [];
      const discovery = { issuer: options.issuer.replace(/\/$/, ""), authorization_endpoint: "https://id.test/authorize", token_endpoint: "https://id.test/token", jwks_uri: "https://id.test/keys", ...found };
      globalThis.fetch = async (url, init = {}) => {
        asked.push({ url: String(url), method: init.method ?? "GET", redirect: init.redirect ?? "follow", headers: init.headers ?? {}, body: init.body === undefined ? null : String(init.body), form: init.body instanceof URLSearchParams });
        return new Response(JSON.stringify(String(url).endsWith("/.well-known/openid-configuration") ? discovery : {}), { status: String(url).endsWith("/token") ? 400 : 200 });
      };
      const oidc = new Oidc(null, { wiki: "https://wiki.test", ...options });
      const { address, kept } = await oidc.start();
      const [state, nonce, verifier] = kept.split(".");
      const { createHash } = await import("node:crypto");
      const challenge = createHash("sha256").update(verifier).digest("base64url");
      const shape = (one) => /^[A-Za-z0-9_-]{43}$/.test(one);
      starts.push({ name, options, discovery, asked: [...asked], address: address.replace(state, "STATE").replace(nonce, "NONCE").replace(challenge, "CHALLENGE"), kept: [state, nonce, verifier].every(shape) && kept.split(".").length === 3 });
      asked.length = 0;
      const provider = await oidc.provider();
      const refused = await oidc.exchange(provider, "a code/with+letters", "a-verifier").then(() => null, (error) => error.message);
      exchanges.push({ name, asked: [...asked], refused });
    }
    // What the wiki says in its log of a provider that does not describe itself as expected,
    // and of an answer to a code that is not a token. `words` is false where the failure is the
    // SyntaxError of the reader of JSON of Node, which `app.ts` answers as a request that is
    // not JSON: 400, where any other failure is 500.
    const described = { issuer: "https://id.test", authorization_endpoint: "https://id.test/authorize", token_endpoint: "https://id.test/token", jwks_uri: "https://id.test/keys" };
    const json = (value) => JSON.stringify(value);
    for (const [name, status, body, words = true] of [
      ["a provider that is down", 500, "{}"],
      ["a provider that is not found", 404, "nothing here"],
      ["another provider", 200, json({ ...described, issuer: "https://other.test" })],
      ["a provider with a slash more", 200, json({ ...described, issuer: "https://id.test//" })],
      ["a provider that names no issuer", 200, "{}"],
      ["an issuer that is null", 200, json({ ...described, issuer: null })],
      ["an issuer that is a number", 200, json({ ...described, issuer: 5 })],
      ["an answer that is null", 200, "null"],
      ["an answer that is a list", 200, "[1]"],
      ["an answer that is a text", 200, json("https://id.test")],
      ["an answer that is not JSON", 200, "<html>", false],
      ["an answer that is empty", 200, "", false],
      ["a provider without keys", 200, json({ ...described, jwks_uri: undefined })],
      ["keys that are not at an address", 200, json({ ...described, jwks_uri: "not an address" })],
      ["keys that are a number", 200, json({ ...described, jwks_uri: 5 })],
      ["a provider without an address to sign in", 200, json({ ...described, authorization_endpoint: undefined })],
      ["an address to sign in that is not one", 200, json({ ...described, authorization_endpoint: "/authorize" })],
    ]) {
      globalThis.fetch = async () => new Response(body, { status });
      const refused = await new Oidc(null, { wiki: "https://wiki.test", issuer: "https://id.test/", clientId: "wiki" }).start().then(() => null, (error) => error.message);
      discoveries.push({ name, status, body, refused, words });
    }
    for (const [name, status, body, found = {}] of [
      ["a code that the provider refuses", 400, json({ error: "invalid_grant" })],
      ["a refusal without a reason", 401, "{}"],
      ["a reason that is null", 400, json({ error: null })],
      ["a reason that is a number", 400, json({ error: 0 })],
      ["a reason that is a list", 400, json({ error: ["a", "b", null] })],
      ["a reason that is an object", 500, json({ error: { code: 1 } })],
      ["a reason that is true", 400, json({ error: true })],
      ["an answer without a token", 200, "{}"],
      ["a token that is empty", 200, json({ id_token: "" })],
      ["a token that is a number", 200, json({ id_token: 5 })],
      ["a token that is zero", 200, json({ id_token: 0, error: "none" })],
      ["a token that is a list", 200, json({ id_token: [] })],
      ["a token with a refusal", 403, json({ id_token: "a.b.c", error: "late" })],
      ["an answer that is not JSON", 200, "<html>"],
      ["an answer that is not JSON, of a server that fails", 502, "Bad Gateway"],
      ["an answer that is null", 200, "null"],
      ["an answer that is a list", 200, "[1]"],
      ["an answer that is a text", 400, json("no")],
      ["a provider without an address for the code", 200, "{}", { token_endpoint: undefined }],
      ["ways to send the secret that are a number", 200, "{}", { token_endpoint_auth_methods_supported: 5 }],
      ["ways to send the secret that are zero", 200, "{}", { token_endpoint_auth_methods_supported: 0 }],
      ["ways to send the secret that are a text", 200, "{}", { token_endpoint_auth_methods_supported: "client_secret_basic client_secret_post" }],
      ["ways to send the secret that are another text", 200, "{}", { token_endpoint_auth_methods_supported: "client_secret_post" }],
      ["ways to send the secret that are an empty text", 200, "{}", { token_endpoint_auth_methods_supported: "" }],
      ["ways to send the secret that are an object", 200, "{}", { token_endpoint_auth_methods_supported: {} }],
      ["ways to send the secret that are true", 200, "{}", { token_endpoint_auth_methods_supported: true }],
      ["ways to send the secret that are false", 200, "{}", { token_endpoint_auth_methods_supported: false }],
    ]) {
      const discovery = { ...described, ...found };
      const asked = [];
      globalThis.fetch = async (url, init = {}) => {
        if (String(url).endsWith("/.well-known/openid-configuration")) return new Response(json(discovery));
        // An address that is none fails in the `fetch` of Node itself, before any network.
        if (url === undefined) return realFetch(url, init);
        asked.push({ url: String(url), authorization: init.headers?.authorization ?? null, body: String(init.body) });
        return new Response(body, { status });
      };
      const oidc = new Oidc(null, { wiki: "https://wiki.test", issuer: "https://id.test", clientId: "wiki", clientSecret: "hush" });
      const refused = await oidc.finish(new URLSearchParams({ state: "s", code: "c" }), "s.n.v").then(() => null, (error) => error.message);
      codes.push({ name, status, body, discovery, asked, refused });
    }
  } finally {
    globalThis.fetch = realFetch;
  }
  write("oidc.json", { now, issuer, audience, sets, cases, starts, exchanges, discoveries, codes });
}
