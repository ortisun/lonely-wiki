// The comments of a document: people of every role, two agents and nobody comment, answer,
// resolve and remove, on a page, on a passage of it, on a diagram and on a picture. The text
// of a comment is drawn as a page is, so texts made to break out of it are written, and each
// answer is compared whole. Then the people that a comment names and their notices, folders
// that close, documents that change, move and are deleted under a comment, a visitor of a
// public wiki, bodies that are wrong in every shape, and someone whose access ended.
const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const query = (path) => encodeURIComponent(path);

const CLEARING = `# Clearing

The bank sends the files at night. The bank sends the totals in the morning, and **the bank** answers by noon.

Fees are *2%* of the total, see [[Home]] and a smile 😀 after the words.

## Later

Ação e reação, coração.
`;

// What a person may write to break out of a comment. Raw HTML stays text, an address that
// runs a script is no link, and a mark of Markdown carries no attribute of its own.
const HOSTILE = [
  "<script>alert(1)</script>",
  "</div></li></ul><script>alert(2)</script>",
  "<img src=x onerror=alert(3)>",
  "<svg onload=alert(4)><a xlink:href=\"javascript:alert(4)\">x</a></svg>",
  "<iframe src=\"javascript:alert(5)\"></iframe>",
  "<a href=\"javascript:alert(6)\" onclick=\"alert(6)\">click</a>",
  "<style>body{display:none}</style><link rel=stylesheet href=//evil.test/x.css>",
  "<!-- a comment --><![CDATA[ x ]]><?php echo 1 ?>",
  "<details open ontoggle=alert(7)><summary>x</summary></details>",
  "<math><mtext><table><mglyph><style><img src=x onerror=alert(8)>",
  "<form action=//evil.test><input name=token><button formaction=javascript:alert(9)>go</button></form>",
  "<meta http-equiv=refresh content=\"0;url=//evil.test\"><base href=//evil.test/>",
  "[click](javascript:alert(10))",
  "[click](JaVaScRiPt:alert(11))",
  "[click](java\tscript:alert(12))",
  "[click](&#106;avascript:alert(13))",
  "[click](data:text/html;base64,PHNjcmlwdD5hbGVydCgxNCk8L3NjcmlwdD4=)",
  "[click](vbscript:msgbox(15))",
  "[click](file:///etc/passwd)",
  "[click](//evil.test/path)",
  "[click](https://example.org/\"onmouseover=\"alert(16))",
  "[click](https://example.org/ \"a\\\" onmouseover=\\\"alert(17)\")",
  "[click](<https://example.org/a b> 'it''s')",
  "<javascript:alert(18)>",
  "<https://example.org/?a=1&b=<script>>",
  "![alt \"><script>alert(19)</script>](https://example.org/x.png \"t\\\"><script>alert(19)</script>\")",
  "![x](javascript:alert(20))",
  "![x](data:image/svg+xml;base64,PHN2ZyBvbmxvYWQ9YWxlcnQoMjEpPg==)",
  "![[card.png|\"><script>alert(22)</script>]]",
  "![[\"><img src=x onerror=alert(23)>]]",
  "[[Home|<script>alert(24)</script>]]",
  "[[\"><script>alert(25)</script>]]",
  "[[staff/Pay|the pay]] and ![[staff/Pay]] and [[nobody wrote this]]",
  "`<script>alert(26)</script>` and ``` `` ` ```",
  "```html\n<script>alert(27)</script>\n```",
  "```\"><script>alert(28)</script>\ncode\n```",
  "```mermaid\nflowchart LR\n  a[\"<script>alert(29)</script>\"] --> b[\"<img src=x onerror=alert(29)>\"]\n  click a \"javascript:alert(29)\"\n```",
  "```mermaid\nnot a diagram <script>alert(30)</script>\n```",
  "$\\href{javascript:alert(31)}{x}$ and $\\htmlClass{evil}{x}$ and $\\url{javascript:alert(31)}$",
  "$$\\includegraphics{https://evil.test/x.png} \\htmlData{a=b}{x} \\htmlStyle{color:red}{x}$$",
  "$<script>alert(32)</script>$ and $\\text{<img src=x onerror=alert(32)>}$",
  "$\\unknown{x}$ and $x^{$ and $\\frac{1}{$",
  "A footnote[^1] and another[^\"><script>].\n\n[^1]: <script>alert(33)</script>\n[^\"><script>]: x",
  "| a | b |\n|---|---|\n| <script>alert(34)</script> | [x](javascript:alert(34)) |",
  "> [!note] <script>alert(35)</script>\n> a quote",
  "- [ ] <input onfocus=alert(36) autofocus>\n- [x] done",
  "# A heading <script>alert(37)</script> {#id onclick=alert(37)}",
  "Line one  \nline two\\\nline three &lt;script&gt;alert(38)&lt;/script&gt; &#60;b&#62; &amp;lt; &nosuch; &constructor;",
  "\u202eright to left\u202c and a zero\u200bwidth and a null\ufffd and \u2028 a separator \u2029 too",
  "@Eva @Bia @Rui @bot @nobody @Eva. (@Eva) `@Eva` [@Eva](https://example.org) @eva @EVA @Eva's e@Eva.test",
  "@<script>alert(39)</script> @\"><img src=x onerror=alert(39)>",
  "https://example.org/a_b_c?x=<y>&z=\"w\" and www.example.org and me@example.org and javascript:alert(40)",
  "~~struck~~ ==marked== ^sup^ ~sub~ ++ins++ :smile: (c) (tm) -- --- ... \"quotes\" 'single'",
  "***\n---\n___\n\n    indented <script>alert(41)</script>\n\n<div markdown=\"1\">\n**bold**\n</div>",
  "{{ 7*7 }} ${7*7} #{7*7} <%= 7*7 %> {% raw %} %s %n \\x00 \\u0000 ' or 1=1 -- ; drop table comments;",
];

export default async function comments({ ask, ownerToken }) {
  // An answer is compared up to its first 2000 letters. A longer one is said again, whole.
  const see = async (method, path, options = {}) => {
    const answer = await ask(method, path, options);
    if (answer.text.length > 1900) await ask("GET", "/health", { note: `the whole answer above: ${answer.text}` });
    return answer;
  };
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const made = {};
  const access = async (name, kind, role) => {
    const answer = await ask("POST", "/api/access", { ...owner, body: { name, kind, role } });
    made[name] = answer.json.principal.id;
    if (kind === "agent") return { headers: { authorization: `Bearer ${answer.json.token}` } };
    return { cookie: (await ask("POST", "/api/session", { body: { token: answer.json.token } })).cookie };
  };
  const eva = await access("Eva", "person", "editor");
  const bia = await access("Bia", "person", "editor");
  const caio = await access("Caio", "person", "proposer");
  const rui = await access("Rui", "person", "reader");
  const bot = await access("bot", "agent", "proposer");
  const spy = await access("spy", "agent", "reader");
  const everyone = { owner, eva, bia, caio, rui, bot, spy, nobody: {} };
  const each = async (method, path, body) => {
    for (const [name, who] of Object.entries(everyone)) await see(method, path, { ...who, body, note: `as ${name}` });
  };
  const write = (path, content, base_revision) => ({ action: "write", path, content, ...(base_revision === undefined ? {} : { base_revision }) });
  const move = (path, new_path, base_revision) => ({ action: "write", path, new_path, base_revision });
  const remove = (path, base_revision) => ({ action: "delete", path, base_revision });
  const publish = (who, message, ...edits) => ask("POST", "/api/changes", { ...who, body: { message, publish: true, edits } });
  const at = async (path) => (await ask("GET", `/api/history?path=${query(path)}`, owner)).json?.[0]?.id;
  const say = async (who, path, text, more = {}) => (await ask("POST", "/api/comments", { ...who, body: { path, text, ...more } })).json?.id;
  const on = (path) => each("GET", `/api/comments?path=${query(path)}`);
  const notices = async () => {
    for (const [name, who] of Object.entries({ owner, eva, bia, caio, rui })) await see("GET", "/api/notices", { ...who, note: `as ${name}` });
  };

  // A wiki with nothing in it.
  await on("Home.md");
  await each("POST", "/api/comments", { path: "Home.md", text: "first" });

  await publish(
    owner, "Fill the wiki",
    write("Home.md", "# Home\n\nStart with [[Clearing]]. The wiki of payments has few words.\n"), write("concepts/Clearing.md", CLEARING), write("concepts/card.png", PIXEL),
    write("concepts/map.mmd", "flowchart LR\n  issuer[Issuer] --> acquirer[Acquirer]\n"), write("staff/Pay.md", "# Pay\n\nThe salary of each one is here.\n"),
    write("notes/Ação & reação 😀.md", "# Ação\n\nWords of the note.\n"),
  );

  // Everyone comments on a page, and each sees what they may resolve and remove.
  await each("POST", "/api/comments", { path: "Home.md", text: "A comment on the first page." });
  await on("Home.md");

  // Answers: to a comment, to an answer, to a comment of another page, to nothing.
  const clearing = "concepts/Clearing.md";
  const first = await say(eva, clearing, "Is it at **night** in every country? See [[Home]] and $x^2$.");
  const second = await say(caio, clearing, "Yes, as far as I know.", { reply_to: first });
  await say(rui, clearing, "An answer to an answer.", { reply_to: second });
  await say(bot, clearing, "An agent answers.", { reply_to: first });
  await say(spy, clearing, "An agent that only reads answers.", { reply_to: first });
  await say(bia, "Home.md", "An answer on another page.", { reply_to: first });
  for (const reply_to of [null, 0, -1, 99999, 2147483647, 2147483648, 1.5, "1", true, [first], { id: first }]) await say(bia, clearing, `answer to ${JSON.stringify(reply_to)}`, { reply_to });

  // On a passage of the page: words that are there, with what stands around them, and not.
  await say(bia, clearing, "Which files?", { passage: { quote: "sends the files at night" } });
  await say(bia, clearing, "The second bank.", { passage: { quote: "The bank", prefix: "at night. ", suffix: " sends the totals" } });
  await say(bia, clearing, "Across marks.", { passage: { quote: "Fees are 2% of the total, see Home and a smile 😀" } });
  await say(caio, clearing, "With spaces of any kind.", { passage: { quote: "answers   by\n noon.  " } });
  await say(caio, clearing, "Not in the page.", { passage: { quote: "sends the papers at midnight" } });
  await say(caio, clearing, "Nothing selected.", { passage: { quote: "" } });
  await say(caio, clearing, "Only spaces.", { passage: { quote: "   " } });
  await say(caio, clearing, "No passage.", { passage: null });
  await say(caio, clearing, "Too long.", { passage: { quote: "The bank sends the files at night. ".repeat(60) } });
  await say(caio, clearing, "Much too long.", { passage: { quote: "x".repeat(20_001) } });
  await say(caio, clearing, "A passage for an answer.", { reply_to: first, passage: { quote: "Ação e reação" } });
  await say(rui, "concepts/map.mmd", "On a diagram.");
  await say(rui, "concepts/map.mmd", "A passage of a diagram.", { passage: { quote: "Issuer" } });
  await say(rui, "concepts/card.png", "On a picture.");
  await say(rui, "concepts/card.png", "A passage of a picture.", { passage: { quote: "card" } });
  await say(rui, "notes/ação & reação 😀", "By the path as a person writes it.", { passage: { quote: "Words of the note." } });
  await say(rui, "nothing.md", "On a page that nobody wrote.");
  await say(rui, "", "Nowhere.");
  await say(rui, "concepts", "On a folder.");
  for (const path of [clearing, "concepts/clearing", "CONCEPTS/CLEARING.MD", "concepts/map.mmd", "concepts/card.png", "notes/Ação & reação 😀.md", "nothing.md", "", "concepts", "/Home.md", " Home.md", "home"]) await on(path);

  // The limits of a text.
  for (const text of ["", " ", "\n\t ", "x".repeat(10_000), "x".repeat(10_001), "😀".repeat(5000), "😀".repeat(5001), `  ${"y".repeat(9_998)}  `, ` ${"z".repeat(10_000)} `, "word ".repeat(2000)]) {
    await say(bia, "notes/Ação & reação 😀.md", text);
  }
  const long = await ask("GET", `/api/comments?path=${query("notes/Ação & reação 😀.md")}`, bia);
  await ask("GET", "/health", { note: `the lengths of the texts: ${(long.json ?? []).map((one) => `${one.text.length}/${one.html.length}`).join(" ")}` });

  // Texts made to break out of the comment, by a person and by an agent, each drawn and whole.
  await publish(owner, "A page for hostile comments", write("notes/Hostile.md", "# Hostile\n\nWords.\n"));
  for (const [index, text] of HOSTILE.entries()) await say(index % 3 === 2 ? bot : caio, "notes/Hostile.md", text);
  await say(caio, "notes/Hostile.md", HOSTILE.join("\n\n"));
  const drawn = await ask("GET", `/api/comments?path=${query("notes/Hostile.md")}`, eva);
  for (const one of drawn.json ?? []) await ask("GET", "/health", { note: `comment ${one.id} is drawn as: ${one.html}` });
  await see("GET", `/api/comments?path=${query("notes/Hostile.md")}`, { ...rui, note: "as rui" });

  // People that a comment names, and what their notices say.
  await ask("POST", "/api/follow", { ...bia, body: { folder: "concepts", on: true } });
  await ask("POST", "/api/follow", { ...rui, body: { folder: "", on: true } });
  await say(caio, clearing, "@Eva and @Bia, and @Rui too. Not @nobody, not `@Eva`, and @Caio is me.");
  await say(eva, clearing, "@eva names herself, @BIA in capitals, @Bia twice.", { reply_to: first });
  await say(bot, clearing, "An agent names @Eva.");
  await say(owner, "staff/Pay.md", "Before the folder closes: @Rui, @Caio.");
  await on(clearing);
  await notices();

  // Resolved and open again, by whoever wrote it, by a person who edits, and by the others.
  const mine = await say(caio, "Home.md", "To resolve.");
  const answer = await say(rui, "Home.md", "An answer to resolve.", { reply_to: mine });
  await each("POST", `/api/comments/${mine}/resolve`, { resolved: true });
  await on("Home.md");
  await each("POST", `/api/comments/${mine}/resolve`, { resolved: false });
  await ask("POST", `/api/comments/${mine}/resolve`, { ...caio, body: { resolved: true } });
  await ask("POST", `/api/comments/${mine}/resolve`, { ...caio, body: { resolved: true } });
  await ask("POST", `/api/comments/${answer}/resolve`, { ...rui, body: { resolved: true } });
  await ask("POST", `/api/comments/${answer}/resolve`, { ...eva, body: { resolved: false } });
  await say(bia, "Home.md", "An answer to what is resolved.", { reply_to: mine });
  await on("Home.md");
  for (const body of [null, [], "x", 5, {}, { resolved: "yes" }, { resolved: 1 }, { resolved: null }, { resolved: "true" }, { RESOLVED: true }, { resolved: true, extra: 1 }, { resolved: [true] }]) {
    await ask("POST", `/api/comments/${mine}/resolve`, { ...eva, body });
  }
  for (const id of ["0", "-1", "abc", "1.5", "1e2", "99999", "2147483647", "2147483648", "99999999999999999999", " 1", "%31", "0x1", "１"]) {
    await ask("POST", `/api/comments/${id}/resolve`, { ...eva, body: { resolved: true } });
    await ask("DELETE", `/api/comments/${id}`, rui);
  }

  // Removed by whoever wrote it and by the owner, with its answers.
  const theirs = await say(rui, "Home.md", "To remove.");
  await say(caio, "Home.md", "An answer that goes with it.", { reply_to: theirs });
  await each("DELETE", `/api/comments/${theirs}`);
  await each("DELETE", `/api/comments/${theirs}`);
  await each("DELETE", `/api/comments/${answer}`);
  await ask("DELETE", `/api/comments/${mine}`, owner);
  await say(bia, "Home.md", "An answer to what was removed.", { reply_to: mine });
  await on("Home.md");

  // A folder that closes: its comments are for whoever reads it.
  const pay = await say(eva, "staff/Pay.md", "Is the salary of **each** one here? @Rui");
  await say(rui, "staff/Pay.md", "It is.", { reply_to: pay, passage: { quote: "salary" } });
  await on("staff/Pay.md");
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [made.Eva] } });
  await on("staff/Pay.md");
  await each("POST", "/api/comments", { path: "staff/Pay.md", text: "From outside, to @Eva." });
  await each("POST", "/api/comments", { path: "staff/Pay.md", text: "An answer from outside.", reply_to: pay });
  await each("POST", "/api/comments", { path: "Home.md", text: "An answer across the wall.", reply_to: pay });
  await each("POST", `/api/comments/${pay}/resolve`, { resolved: true });
  await each("DELETE", `/api/comments/${pay + 1}`);
  await say(caio, clearing, "A link into the closed folder: [[staff/Pay]] and ![[staff/Pay]].");
  await on("staff/Pay.md");
  await on(clearing);
  await notices();
  const rules = (await ask("GET", "/api/access", owner)).json?.closed ?? [];
  for (const rule of rules) await ask("DELETE", `/api/closed/${rule.id}`, owner);
  await on("staff/Pay.md");

  // A page that changes under a comment: the passage moves, changes, and goes away.
  await publish(eva, "Words before", write(clearing, CLEARING.replace("The bank sends the files", "Every day of the week. The bank sends the files"), await at(clearing)));
  await on(clearing);
  await publish(eva, "Other words", write(clearing, "# Clearing\n\nThe bank answers by noon.\n", await at(clearing)));
  await on(clearing);
  await say(bia, clearing, "On the new words.", { passage: { quote: "answers by noon" } });
  await say(bia, clearing, "On the old words.", { passage: { quote: "sends the files at night" } });

  // A page that moves, into a closed folder and out, and one that is deleted and written again.
  await publish(eva, "Move", move(clearing, "process/The clearing.md", await at(clearing)));
  await on(clearing);
  await on("process/The clearing.md");
  await say(rui, clearing, "By the path it had.", { reply_to: first });
  await say(rui, "process/the clearing", "By the path it has.");
  await ask("POST", "/api/closed", { ...owner, body: { folder: "board", readers: [made.Bia] } });
  await publish(owner, "Into the closed folder", move("process/The clearing.md", "board/Clearing.md", await at("process/The clearing.md")));
  await on("board/Clearing.md");
  await on(clearing);
  await each("POST", "/api/comments", { path: clearing, text: "After it moved behind the wall.", reply_to: first });
  await each("POST", `/api/comments/${first}/resolve`, { resolved: true });
  await publish(owner, "Out of the closed folder", move("board/Clearing.md", clearing, await at("board/Clearing.md")));
  await on(clearing);
  await publish(eva, "Delete", remove(clearing, await at(clearing)));
  await on(clearing);
  await each("POST", "/api/comments", { path: clearing, text: "On a page that was deleted." });
  await each("POST", `/api/comments/${first}/resolve`, { resolved: false });
  await each("DELETE", `/api/comments/${second}`);
  await publish(eva, "Write where it was", write(clearing, "# Clearing\n\nA new page.\n"));
  await on(clearing);
  await say(caio, clearing, "On the page that is there now.", { passage: { quote: "A new page." } });
  await on(clearing);
  await notices();

  // A wiki that anybody reads: a visitor reads the comments and writes none.
  await ask("POST", "/api/visitors", { ...owner, body: { on: true } });
  await see("GET", `/api/comments?path=${query("Home.md")}`);
  await see("GET", `/api/comments?path=${query("staff/Pay.md")}`);
  await see("GET", `/api/comments?path=${query("board/Clearing.md")}`);
  await ask("GET", "/api/comments");
  await ask("POST", "/api/comments", { body: { path: "Home.md", text: "A visitor writes." } });
  await ask("POST", `/api/comments/${mine}/resolve`, { body: { resolved: true } });
  await ask("DELETE", `/api/comments/${first}`);
  await ask("GET", `/api/comments?path=${query("Home.md")}`, { headers: { authorization: "Bearer lw_invented_invented_invented" } });
  await ask("POST", "/api/visitors", { ...owner, body: { on: false } });

  // Bodies that are not a comment, by a person and by an agent.
  const bodies = [
    null, [], "x", 5, true, {}, { path: "Home.md" }, { text: "words" }, { path: 5, text: "words" }, { path: null, text: "words" }, { path: ["Home.md"], text: "words" }, { path: "Home.md", text: 5 }, { path: "Home.md", text: null },
    { path: "Home.md", text: ["words"] }, { path: "Home.md", text: { text: "words" } }, { path: "Home.md", text: "words", passage: "words" }, { path: "Home.md", text: "words", passage: [] }, { path: "Home.md", text: "words", passage: {} },
    { path: "Home.md", text: "words", passage: { quote: 5 } }, { path: "Home.md", text: "words", passage: { quote: "few words", prefix: 5 } }, { path: "Home.md", text: "words", passage: { quote: "few words", suffix: null } },
    { path: "Home.md", text: "words", passage: { quote: "few words", prefix: "p".repeat(201) } }, { path: "Home.md", text: "words", passage: { quote: "few words", suffix: "s".repeat(201) } },
    { path: "Home.md", text: "words", passage: { QUOTE: "few words" } }, { path: "Home.md", text: "words", passage: { quote: "few words", extra: 1 } }, { path: "Home.md", text: "words", extra: { a: 1 } }, { PATH: "Home.md", TEXT: "words" },
    { path: "../Home.md", text: "words" }, { path: "a/../Home.md", text: "words" }, { path: "Home.md\u0000", text: "words" }, { path: "Home.md", text: "a\u0000b" }, { path: "<script>alert(1)</script>", text: "words" },
    { path: `${"d/".repeat(200)}x.md`, text: "words" }, { path: "n".repeat(5000), text: "words" }, { path: "Home.md", text: "words", reply_to: "first" }, { path: "Home.md", text: "words", reply_to: 1e20 },
  ];
  for (const body of bodies) {
    await ask("POST", "/api/comments", { ...rui, body });
    await ask("POST", "/api/comments", { ...bot, body });
  }
  for (const raw of ["", "{", "[1,2", "null", "true", "\"Home.md\"", "{\"path\":\"Home.md\",\"text\":\"one\",\"text\":\"two\"}", "\ufeff{\"path\":\"Home.md\",\"text\":\"words\"}", "{\"path\":\"Home.md\",\"text\":\"words\"} trailing"]) {
    await ask("POST", "/api/comments", { ...rui, raw });
  }
  await ask("POST", "/api/comments", { ...rui, headers: { "content-type": "text/plain" }, body: { path: "Home.md", text: "words" } });
  await ask("POST", "/api/comments", { ...rui, headers: { "content-type": null }, body: { path: "Home.md", text: "words" } });
  await ask("POST", "/api/comments", { ...rui, headers: { origin: "http://evil.test" }, body: { path: "Home.md", text: "words" } });
  await ask("DELETE", `/api/comments/${mine}`, { ...rui, headers: { "sec-fetch-site": "cross-site" } });
  await ask("POST", `/api/comments/${mine}/resolve`, { ...eva, raw: "{" });

  // The addresses take their methods, and nothing after them. A path is asked in every shape.
  for (const [method, path] of [
    ["PUT", "/api/comments"], ["DELETE", "/api/comments"], ["HEAD", "/api/comments"], ["GET", "/api/comments/"], ["GET", "/api/comments/1"], ["POST", "/api/comments/1"], ["PUT", "/api/comments/1"], ["GET", "/api/comments/1/resolve"],
    ["DELETE", "/api/comments/1/resolve"], ["POST", "/api/comments/1/resolve/again"], ["GET", "/api/Comments"], ["GET", "/api/comments?path="], ["GET", "/api/comments?path"], ["GET", "/api/comments?path=Home.md&path=staff/Pay.md"],
    ["GET", "/api/comments?PATH=Home.md"], ["GET", "/api/comments?path=%ZZ"], ["GET", "/api/comments?path=Home.md%00"], ["GET", "/api/comments?path=..%2FHome.md"], ["GET", "/api/comments?path=home+md"], ["GET", "/api/comments?other=1"],
  ]) {
    await ask(method, path, rui);
  }

  // Someone whose access ended, and what the others see of their comments after it.
  await ask("DELETE", `/api/access/${made.Rui}`, owner);
  await ask("GET", `/api/comments?path=${query("Home.md")}`, rui);
  await ask("POST", "/api/comments", { ...rui, body: { path: "Home.md", text: "After the end." } });
  await say(caio, "Home.md", "@Rui is gone, @Eva is here.");
  await on("Home.md");
  await on("staff/Pay.md");
  await notices();
}
