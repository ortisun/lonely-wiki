// The name, the logo and the menu of the wiki: a session with the owner, people of every
// other role, an agent and nobody. Names and labels with HTML, scripts, long texts and text
// outside ASCII, a logo of every kind of image and of what is no image, in folders that are
// closed and opened, that moves, changes and is deleted, a menu with links to documents that
// move and are deleted and to outside addresses of every shape, and bodies that are wrong in
// every shape.
//
// Three things here are compared outside `ask`, and go into the lines to compare as the note
// of a request:
//
// *   **The logo.** compare.mjs shows no `ETag` and reads a body as text. `logo()` asks
//     `/logo` again, and notes its tag, its length and the fingerprint of its bytes.
// *   **What is kept.** `/api/me` shows the menu to each reader without what that reader may
//     not read, and tools/compare/requests/shell.mjs asks it. `rows()` notes the table
//     `settings` of the server that is asked, whole: the name,
//     the number of the logo and the menu as its text, which the other server must read.
import { createHash } from "node:crypto";

import { kept } from "../kept.mjs";

const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const PNG = Buffer.from("89504e470d0a1a0a00", "hex").toString("base64");
const JPEG = Buffer.from("ffd8ffe000104a464946", "hex").toString("base64");
const GIF = Buffer.from("GIF89a\u0001\u0000\u0001\u0000", "latin1").toString("base64");
const WEBP = Buffer.from("RIFF\u0000\u0000\u0000\u0000WEBP", "latin1").toString("base64");
const PDF = Buffer.from("%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n", "latin1").toString("base64");
const query = (path) => encodeURIComponent(path);

export default async function settings({ ask, base, ownerToken }) {
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const made = {};
  const access = async (name, kind, role) => {
    const answer = await ask("POST", "/api/access", { ...owner, body: { name, kind, role } });
    made[name] = answer.json.principal.id;
    if (kind === "agent") return { headers: { authorization: `Bearer ${answer.json.token}` } };
    return { cookie: (await ask("POST", "/api/session", { body: { token: answer.json.token } })).cookie };
  };
  const eva = await access("Eva", "person", "editor");
  const caio = await access("Caio", "person", "proposer");
  const rui = await access("Rui", "person", "reader");
  const bot = await access("bot", "agent", "proposer");
  const everyone = { owner, eva, caio, rui, bot, nobody: {} };
  const each = async (method, path, body) => {
    for (const [name, who] of Object.entries(everyone)) await ask(method, path, { ...who, body, note: `as ${name}` });
  };
  const write = (path, content, base_revision) => ({ action: "write", path, content, ...(base_revision === undefined ? {} : { base_revision }) });
  const move = (path, new_path, base_revision) => ({ action: "write", path, new_path, base_revision });
  const remove = (path, base_revision) => ({ action: "delete", path, base_revision });
  const publish = (who, message, ...edits) => ask("POST", "/api/changes", { ...who, body: { message, publish: true, edits } });
  const at = async (path) => (await ask("GET", `/api/history?path=${query(path)}`, owner)).json?.[0]?.id;
  /** The owner saves no name, no logo and no menu, but for what is changed. */
  const save = (changes, who = owner) => ask("POST", "/api/settings", { ...who, body: { name: "", logo: null, menu: [], ...changes } });
  const shown = () => ask("GET", "/api/settings", owner);

  /** The logo as someone gets it: the request that compare.mjs shows, with its tag and its bytes as a note. */
  const logo = async (who = {}, headers = {}, path = "/logo") => {
    const sent = { ...(who.cookie ? { cookie: who.cookie } : {}), ...(who.headers ?? {}), ...headers };
    const response = await fetch(base + path, { headers: sent });
    const bytes = Buffer.from(await response.arrayBuffer());
    const said = `${response.status} etag=${response.headers.get("etag")} type=${response.headers.get("content-type")} bytes=${bytes.length} sha256=${createHash("sha256").update(bytes).digest("hex").slice(0, 16)}`;
    return ask("GET", path, { ...who, headers: { ...(who.headers ?? {}), ...headers }, note: said });
  };
  /** The tag of the logo now. */
  const tag = async () => (await fetch(`${base}/logo`)).headers.get("etag");
  /** What the server kept, as a line to compare. */
  const rows = async (after) => {
    const found = await kept("select key, value from settings where key in ('name', 'logo', 'menu') order by key");
    await ask("GET", "/health", { note: `kept after ${after}: ${JSON.stringify(found)}` });
  };

  // A wiki with no name, no logo and no menu, and who may ask.
  await each("GET", "/api/settings");
  await logo();
  await logo(owner);
  await rows("nothing");
  await each("POST", "/api/settings", { name: "Mine", logo: null, menu: [] });
  await each("POST", "/api/settings", {});
  await each("POST", "/api/settings", { name: 5 });
  await shown();
  await rows("who may not save");

  await publish(
    owner, "Fill the wiki",
    write("Home.md", "# Home\n"), write("guides/Start here.md", "# Start\n"), write("staff/Pay.md", "# Pay\n"), write("map.mmd", "flowchart LR\n  a --> b\n"),
    write("brand/logo.png", PIXEL), write("brand/mark.jpg", JPEG), write("brand/photo.JPEG", JPEG), write("brand/anim.gif", GIF), write("brand/pic.webp", WEBP),
    write("staff/seal.png", PIXEL), write("rules/Fees 2026.pdf", PDF), write("marca/Logótipo ação 😀.png", PIXEL), write("notes/Ação & reação 😀.md", "# Ação\n"),
  );
  await shown();

  // The name: spaces, HTML, scripts, text outside ASCII, and its limit as JavaScript counts it.
  const names = [
    "  Payments   handbook ", "Payments", "", "   ", "\t\n", "a\n\nb\tc\r\nd", "<script>alert(1)</script>", "<img src=x onerror=alert(1)>", "</title><svg onload=alert(1)>", "\"quoted\" & 'single' \\ back",
    "{{title}} ${name} %s %00", "Ação e reação 😀", "e\u0301", "ﬁ ½ Ⅷ", "İstanbul ǆ ß", "日本語のウィキ", "مرحبا بالعالم", "\u202eevil\u202c", "a\u200bb\u200dc", "\ufeff x \ufeff", "a\u00a0\u00a0b\u2003c\u2028d\u2029e",
    "a\u0085b", "a\u0000b", "a\u0007b\u001b[31m", "x".repeat(60), "x".repeat(61), ` ${"x".repeat(60)} `, "é".repeat(60), "é".repeat(61), "e\u0301".repeat(60), "😀".repeat(30), "😀".repeat(31),
    `${"x ".repeat(30)}`, `${"x  ".repeat(31)}`, " ".repeat(1000), " ".repeat(1001), "x".repeat(1000), "x".repeat(1001), "😀".repeat(500), "😀".repeat(501),
  ];
  for (const name of names) {
    await save({ name });
    await shown();
  }
  await rows("the names");
  for (const name of [5, null, true, [], {}, ["Payments"], { name: "Payments" }]) await save({ name });
  await save({ name: "Payments" });

  // The logo: every kind of image, every path of one, and what is no image.
  const logos = [
    "brand/logo.png", " brand/logo.png ", "\tbrand/logo.png\n", "brand/LOGO.PNG", "BRAND/logo.png", "/brand/logo.png", "brand/logo", "brand/mark.jpg", "brand/photo.JPEG", "brand/photo.jpeg", "brand/anim.gif", "brand/pic.webp",
    "marca/Logótipo ação 😀.png", "marca/logótipo ação 😀.PNG", "staff/seal.png", "Home.md", "home", "guides/Start here", "map.mmd", "rules/Fees 2026.pdf", "brand/none.png", "brand", "brand/", "", "  ", "\u00a0",
    "../brand/logo.png", "brand/../brand/logo.png", "brand//logo.png", "brand\\logo.png", "%2e%2e/brand/logo.png", "brand/logo.png%00", "https://example.com/logo.png", "data:image/png;base64,iVBORw0KGgo=", "javascript:alert(1)",
    "<script>alert(1)</script>.png", "`x`.png", "x".repeat(1000), "x".repeat(1001), `${"d/".repeat(400)}x.png`,
  ];
  for (const path of logos) {
    await save({ name: "Payments", logo: path });
    await shown();
    await logo();
  }
  await save({ logo: "brand/logo.png\u0000" });
  for (const path of [5, 0, true, false, [], {}, ["brand/logo.png"], { path: "brand/logo.png" }]) await save({ logo: path });
  await rows("the logos");

  // The logo as each one gets it, and as a browser that has it asks for it.
  await save({ name: "Payments", logo: "brand/logo.png" });
  for (const who of Object.values(everyone)) await logo(who);
  await logo({ headers: { authorization: "Bearer lw_invented_invented_invented" } });
  const first = await tag();
  for (const has of [first, `W/${first}`, `${first}, "0"`, `"0", ${first}`, "*", first.replaceAll("\"", ""), "\"0\"", "", " ", ` ${first} `, first.toUpperCase(), "\"" + "9".repeat(400) + "\""]) {
    await logo({}, { "if-none-match": has });
  }
  await logo({}, { "if-match": first });
  await logo({}, { "if-modified-since": "Thu, 24 Dec 2026 12:00:00 GMT" });
  await logo({}, { range: "bytes=0-3" });
  await logo({}, { accept: "text/html" });
  for (const path of ["/logo?v=1", "/logo?v=999999", "/logo?v=abc", "/logo?v=", "/logo?", "/logo?path=staff/seal.png", "/logo?v=1&v=2", "/logo/", "/logo/1", "/logo.png", "/LOGO", "/logo%2F", "/%6Cogo", "/logo%00", "/api/logo", "/raw/logo"]) {
    await logo({}, {}, path);
  }
  await ask("HEAD", "/logo");
  await ask("HEAD", "/logo", { headers: { "if-none-match": first } });
  for (const method of ["POST", "PUT", "DELETE", "PATCH", "OPTIONS"]) await ask(method, "/logo", owner);

  // The image changes: its version and its tag change with it. Then it moves, and is deleted.
  await publish(eva, "Another image", write("brand/logo.png", PNG, await at("brand/logo.png")));
  await shown();
  await logo();
  await logo({}, { "if-none-match": first });
  await logo({}, { "if-none-match": await tag() });
  await publish(eva, "Move", move("brand/logo.png", "pictures/mark.png", await at("brand/logo.png")));
  await shown();
  await logo();
  await rows("the logo moved");
  await publish(eva, "Delete", remove("pictures/mark.png", await at("pictures/mark.png")));
  await shown();
  await logo();
  await save({ name: "Payments", logo: "pictures/mark.png" });
  await save({ name: "Payments", logo: "brand/logo.png" });
  await publish(eva, "Write where it was", write("pictures/mark.png", PIXEL));
  await shown();
  await logo();
  await rows("the logo was deleted, and written again");

  // Closed folders: the logo is public only as a visitor would see it.
  await save({ name: "Payments", logo: "staff/seal.png" });
  await logo();
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [made.Eva] } });
  await shown();
  for (const who of Object.values(everyone)) await logo(who);
  await save({ name: "Payments", logo: "staff/seal.png" });
  await save({ name: "Payments", logo: "staff/SEAL.png" });
  await save({ name: "Payments", logo: "brand/mark.jpg" });
  await logo();
  // A page that is closed, and a folder that only some people change.
  await ask("POST", "/api/closed", { ...owner, body: { folder: "brand/mark.jpg", readers: [] } });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "marca", readers: [], mode: "write" } });
  await shown();
  await logo();
  await save({ name: "Payments", logo: "brand/mark.jpg" });
  await save({ name: "Payments", logo: "marca/Logótipo ação 😀.png" });
  await shown();
  await logo();
  // The logo moves into the closed folder, and the rules are taken away.
  await publish(owner, "Into the closed folder", move("marca/Logótipo ação 😀.png", "staff/Logótipo.png", await at("marca/Logótipo ação 😀.png")));
  await shown();
  await logo();
  for (const rule of (await ask("GET", "/api/access", owner)).json?.closed ?? []) await ask("DELETE", `/api/closed/${rule.id}`, owner);
  await shown();
  await logo();
  await rows("the closed folders");

  // The menu: documents by every spelling, and outside addresses of every shape.
  const link = (label, to) => ({ label, to });
  const menus = [
    [link("Start here", "guides/Start here.md"), link(" Status ", " https://status.example.com/now?x=1 "), link("Pay", "staff/Pay.md"), link("The map", "map.mmd")],
    [link("The map", "map.mmd"), link("Start here", "guides/Start here.md")],
    [link("Home", "home"), link("Home again", "HOME.md"), link("Home, with a bar", "/Home.md"), link("An image", "brand/mark.jpg"), link("A file", "rules/Fees 2026.pdf"), link("Ação", "notes/ação & reação 😀")],
    [link("Twice", "Home.md"), link("Twice", "Home.md")],
    [link("<script>alert(1)</script>", "Home.md"), link("<img src=x onerror=alert(1)>", "Home.md"), link("\"quoted\" & 'single'", "Home.md"), link("Ação e reação 😀", "Home.md"), link("e\u0301", "Home.md"), link("  many   spaces\there ", "Home.md"), link("\u202eevil", "Home.md"), link("javascript:alert(1)", "Home.md"), link("https://example.com", "Home.md")],
    [link("x".repeat(40), "Home.md"), link("é".repeat(40), "Home.md"), link("😀".repeat(20), "Home.md"), link(` ${"x".repeat(40)} `, "Home.md"), link("e\u0301".repeat(40), "Home.md")],
    Array.from({ length: 12 }, (_, index) => link(`Link ${index}`, "Home.md")),
    [link("Upper", "HTTPS://Exämple.COM:443/a b/../ç?q=<x>&y=\"z\"#frag ment"), link("Escapes", "https://example.com/%7Euser/%zz?a=%20"), link("Punycode", "https://xn--exmple-cua.com"), link("Tab", "https://exa\tmple.com/pa\nth"), link("Back", "https://example.com\\path\\to"), link("Six", "https://[::1]/x"), link("Three numbers", "https://1.2.3/"), link("Hex", "https://0x7f.1/"), link("Dot", "https://EXAMPLE.com./"), link("日本", "https://例え.jp/パス?ク=エ#フ"), link("💩", "https://💩.la/"), link("Sharp", "https://faß.de/")],
    [link("Port", "https://example.com:080/x"), link("No port", "https://example.com:/x"), link("Default", "https://example.com:443/"), link("No user", "https://@example.com/"), link("Two dots", "https://a..b/"), link("Dash", "https://-a.com/"), link("Under", "https://a_b.com/"), link("Soft", "https://a\u00adb.com/"), link("Turned", "https://example.com/a\u202eb"), link("Width", "https://exam\u200bple.com/"), link("Escaped host", "https://exa%6dple.com/"), link("Dz", "https://ǆ.com/")],
    [link("Script", "https://example.com/<script>alert(1)</script>"), link("Quote", "https://example.com/\"onmouseover=\"alert(1)"), link("Query", "https://example.com/?next=javascript:alert(1)&a=b c#<x>"), link("Long", `https://example.com/${"a".repeat(480)}`), link("Nul", "https://example.com/\u0000"), link("Emoji", "https://example.com/😀?😀=😀#😀"), link("Percent", "https://example.com/100%"), link("Dots", "https://example.com/a/./b/../../c"), link("Space", "https://example.com/ a "), link("IPv4", "https://127.0.0.1:8443/"), link("Ipv6", "https://[2001:DB8::1]:443/"), link("Case", "hTtPs://ExAmPlE.CoM/PaTh")],
  ];
  for (const menu of menus) {
    await save({ name: "Payments", menu });
    await shown();
  }
  await rows("the menus");
  // One link at a time, each refused or kept for its own reason. No host here has a name that
  // starts with `xn--` and is not Punycode, such as `xn--a.com`: the Node server keeps such an
  // address and the Rust server refuses it (docs/server-in-rust.md, "Where the two servers
  // differ today").
  const links = [
    link("Old", "http://example.com"), link("Run", "javascript:alert(1)"), link("Run", "JavaScript:alert(1)"), link("Run", " javascript:alert(1)"), link("Run", "java\tscript:alert(1)"), link("Data", "data:text/html,<script>alert(1)</script>"),
    link("Mail", "mailto:ana@example.com"), link("File", "file:///etc/passwd"), link("Ftp", "ftp://example.com/"), link("Blob", "blob:https://example.com/1"), link("View", "view-source:https://example.com"), link("Ws", "wss://example.com/"),
    link("Near", "//example.com/x"), link("Bars", "\\\\example.com\\x"), link("One bar", "https:/example.com"), link("No bar", "https:example.com"), link("Back", "https:\\\\example.com\\path"), link("Colon", "notes/a:b.md"), link("Drive", "C:\\x.md"), link("Drive", "C:/x.md"),
    link("Bad", "https://"), link("Bad", "https:///"), link("Bad", "https://?x"), link("Bad", "https://#x"), link("Port", "https://example.com:99999/"), link("Port", "https://example.com:port/"), link("Space", "https://exa mple.com/"), link("Zero", "https://%00/"), link("Bar", "https://a%2fb/"),
    link("Turned", "https://\u202eexample.com/"), link("Angle", "https://<x>.com/"), link("Bracket", "https://[::1/"), link("Numbers", "https://1.2.3.4.5/"), link("Number", "https://256.1.1.1/"), link("Long host", `https://${"a".repeat(300)}.com/`), link("Long label", `https://${"a".repeat(64)}.com/`),
    link("Secret", "https://ana:pw@example.com/"), link("User", "https://ana@example.com/"), link("Password", "https://:pw@example.com/"), link("Empty password", "https://user:@example.com/"),
    link("Escaped user", "https://%61na@example.com/"), link("Long", `https://example.com/${"a".repeat(481)}`), link("Long", `https://example.com/${"😀".repeat(241)}`), link("Long", `https://example.com/${"😀".repeat(240)}`), link("Long", "h".repeat(4000)), link("Long", "h".repeat(4001)),
    link("   ", "Home.md"), link("", "Home.md"), link("\u00a0\ufeff", "Home.md"), link("\u200b", "Home.md"), link("x".repeat(41), "Home.md"), link("é".repeat(41), "Home.md"), link("😀".repeat(21), "Home.md"), link("x".repeat(1000), "Home.md"), link("x".repeat(1001), "Home.md"),
    link("Nothing", "Nowhere.md"), link("Empty", "  "), link("Empty", ""), link("Folder", "guides"), link("Folder", "guides/"), link("Leaves", "../Home.md"), link("Escaped", "Home.md%00"), link("Nul", "Home.md\u0000"), link("<b>Bold</b>", "<script>alert(1)</script>"), link("`x`", "`y`"),
  ];
  for (const one of links) await save({ name: "Payments", menu: [link("Home", "Home.md"), one] });
  await save({ menu: Array.from({ length: 13 }, (_, index) => link(`Link ${index}`, "Home.md")) });
  await save({ menu: Array.from({ length: 13 }, () => link("", "")) });
  await save({ menu: Array.from({ length: 100 }, () => link("", "")) });
  await save({ menu: Array.from({ length: 101 }, () => link("", "")) });
  // The name is checked first, then the logo, then the menu.
  await save({ name: "x".repeat(61), logo: "brand/none.png", menu: [link("", "")] });
  await save({ name: "x", logo: "brand/none.png", menu: [link("", "")] });
  await save({ name: "x", logo: "Home.md", menu: [link("", "")] });
  await shown();
  await rows("the links that were refused");

  // A menu whose documents move, are deleted and are closed.
  await save({ name: "Payments", logo: "brand/mark.jpg", menu: [link("Start here", "guides/Start here.md"), link("Status", "https://status.example.com/"), link("Pay", "staff/Pay.md"), link("The map", "map.mmd"), link("Ação", "notes/Ação & reação 😀.md")] });
  await publish(eva, "Move", move("guides/Start here.md", "Begin.md", await at("guides/Start here.md")));
  await shown();
  await publish(eva, "Delete", remove("Begin.md", await at("Begin.md")));
  await shown();
  await publish(eva, "Delete", remove("map.mmd", await at("map.mmd")));
  await publish(eva, "Write where it was", write("map.mmd", "flowchart LR\n  b --> c\n"));
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [] } });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "notes/Ação & reação 😀.md", readers: [made.Eva] } });
  await shown();
  await save({ name: "Payments", menu: [link("Pay", "staff/Pay.md"), link("Gone", "Begin.md"), link("Old path", "guides/Start here.md")] });
  await rows("the documents of the menu moved");

  // Bodies that are not the settings.
  const good = link("Home", "Home.md");
  const bodies = [
    null, [], "x", 5, true, {}, { name: "x" }, { name: "x", logo: null }, { logo: null, menu: [] }, { name: "x", menu: [] }, { name: null, logo: null, menu: [] }, { name: "x", logo: undefined, menu: [] },
    { name: "x", logo: null, menu: null }, { name: "x", logo: null, menu: {} }, { name: "x", logo: null, menu: "Home.md" }, { name: "x", logo: null, menu: 5 }, { name: "x", logo: null, menu: [null] }, { name: "x", logo: null, menu: ["Home.md"] },
    { name: "x", logo: null, menu: [[]] }, { name: "x", logo: null, menu: [5] }, { name: "x", logo: null, menu: [{}] }, { name: "x", logo: null, menu: [{ label: "Home" }] }, { name: "x", logo: null, menu: [{ to: "Home.md" }] },
    { name: "x", logo: null, menu: [good, { label: 5, to: "Home.md" }] }, { name: "x", logo: null, menu: [good, { label: "Home", to: null }] }, { name: "x", logo: null, menu: [{ label: "Home", to: { path: "Home.md" } }] },
    { name: "x", logo: null, menu: [{ label: ["Home"], to: "Home.md" }] }, { name: "x", logo: null, menu: [{ label: "Home", url: "https://example.com/" }] }, { name: "x", logo: null, menu: [{ label: "Home", document: 1 }] },
    { name: "x", logo: null, menu: [{ ...good, icon: "<svg onload=alert(1)>", missing: true }], theme: "dark", limits: { name: 1000 } }, { NAME: "x", LOGO: null, MENU: [] },
    { name: 5, logo: 5, menu: 5 }, { name: "x".repeat(1001), logo: "x".repeat(1001), menu: [] }, { name: "x", logo: null, menu: [{ label: "x".repeat(1001), to: "x".repeat(4001) }] },
  ];
  for (const body of bodies) await ask("POST", "/api/settings", { ...owner, body });
  for (const raw of ["", "{", "[1,2", "null", "{\"name\":\"x\",\"logo\":null,\"menu\":[]", "{\"name\":\"first\",\"name\":\"second\",\"logo\":null,\"menu\":[]}", "\ufeff{\"name\":\"marked\",\"logo\":null,\"menu\":[]}", "{\"name\":\"x\",\"logo\":null,\"menu\":[]} trailing", "{\"name\":\"\\u00e9\\ud83d\\ude00\",\"logo\":null,\"menu\":[]}"]) {
    await ask("POST", "/api/settings", { ...owner, raw });
  }
  await shown();
  for (const headers of [{ "content-type": "text/plain" }, { "content-type": null }, { origin: "http://evil.test" }, { "sec-fetch-site": "cross-site" }, { "content-type": "application/json; charset=utf-8", "sec-fetch-site": "same-origin" }]) {
    await ask("POST", "/api/settings", { ...owner, headers, body: { name: "By a header", logo: null, menu: [] } });
  }
  for (const [method, path] of [["PUT", "/api/settings"], ["DELETE", "/api/settings"], ["PATCH", "/api/settings"], ["HEAD", "/api/settings"], ["GET", "/api/settings/"], ["GET", "/api/settings/name"], ["POST", "/api/settings/logo"], ["GET", "/api/Settings"], ["GET", "/api/%73ettings"], ["GET", "/api/settings?name=x"]]) {
    await ask(method, path, { ...owner, body: { name: "x", logo: null, menu: [] } });
  }
  await shown();
  await rows("the wrong bodies");

  // A wiki that anybody reads: a visitor gets the logo, and not the settings.
  await save({ name: "Payments", logo: "brand/mark.jpg", menu: [good] });
  await ask("POST", "/api/visitors", { ...owner, body: { on: true } });
  await each("GET", "/api/settings");
  await each("POST", "/api/settings", { name: "By someone", logo: null, menu: [] });
  for (const who of Object.values(everyone)) await logo(who);
  await ask("POST", "/api/visitors", { ...owner, body: { on: false } });

  // Someone whose access ended still gets the logo, and the owner takes everything away.
  await ask("DELETE", `/api/access/${made.Eva}`, owner);
  await logo(eva);
  await ask("GET", "/api/settings", eva);
  await save({});
  await shown();
  await logo();
  await rows("everything was taken away");
}
