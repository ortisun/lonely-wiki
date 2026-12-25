// The highlights of each person: people of every role, two agents and nobody mark passages of
// pages, with and without what stands around them, across bold words, links, formulas, embeds
// and characters of two units. A passage that several people marked is popular with two, as
// POPULAR_HIGHLIGHTS says here. Then the notes, what another person may not touch, the limits,
// documents that change, move, close and are deleted under a highlight, a visitor of a public
// wiki, bodies that are wrong in every shape, and someone whose access ended.
export const env = { POPULAR_HIGHLIGHTS: "2" };

const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const query = (path) => encodeURIComponent(path);

const CLEARING = `---
title: Clearing
tags: [money]
---
# Clearing

The bank sends the files at night. The bank sends the totals in the morning, and **the bank** answers by noon.

Fees are *2%* of the total, see [[Home]] and [the rules](https://example.org/rules "the rules").

A formula $x^2 + y^2$ and \`code of the bank\` and a smile 😀 after the 😀😀 words — "quoted", it's done.

![[card.png]]

![[map.mmd]]

## Later

| Day | Files |
|---|---|
| Monday | 12 |
| Tuesday | 15 |

- one item of the list
- another item of the list

> A quoted line of the page.

<b>raw</b> html stays as text.

Ação e reação, coração.
`;

export default async function highlights({ ask, ownerToken }) {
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
  const mark = (who, path, quote, more = {}) => ask("POST", "/api/highlights", { ...who, body: { path, quote, ...more } });
  const on = (path) => each("GET", `/api/highlights?path=${query(path)}`);
  const all = () => each("GET", "/api/highlights");

  // A wiki with nothing in it.
  await all();
  await on("Home.md");
  await each("POST", "/api/highlights", { path: "Home.md", quote: "words" });

  await publish(
    owner, "Fill the wiki",
    write("Home.md", "# Home\n\nStart with [[Clearing]]. The wiki of payments has few words.\n"), write("concepts/Clearing.md", CLEARING), write("concepts/card.png", PIXEL),
    write("concepts/map.mmd", "flowchart LR\n  issuer[Issuer] --> acquirer[Acquirer]\n"), write("staff/Pay.md", "# Pay\n\nThe salary of each one is here.\n"),
    write("notes/Short.md", "word\n"), write("notes/Empty.md", ""), write("notes/Title only.md", "# Title only\n"),
  );

  // Every person and every agent marks the same words, and each sees its own.
  await each("POST", "/api/highlights", { path: "concepts/Clearing.md", quote: "sends the files at night" });
  await on("concepts/Clearing.md");
  await all();

  // Words that are there twice, told apart by what stands around them, and words across marks.
  const clearing = "concepts/Clearing.md";
  await mark(eva, clearing, "The bank");
  await mark(eva, clearing, "The bank", { prefix: "at night. ", suffix: " sends the totals" });
  await mark(eva, clearing, "the bank", { prefix: "and ", suffix: " answers" });
  await mark(eva, clearing, "the bank", { prefix: "nothing like it ", suffix: " nor this" });
  await mark(bia, clearing, "Fees are 2% of the total, see Home and the rules");
  await mark(bia, clearing, "x^2 + y^2");
  await mark(bia, clearing, "code of the bank");
  await mark(bia, clearing, "a smile 😀 after the 😀😀 words");
  await mark(bia, clearing, "😀", { prefix: "the 😀", suffix: " words" });
  await mark(bia, clearing, "\"quoted\", it's done.");
  await mark(caio, clearing, "Monday");
  await mark(caio, clearing, "Monday 12 Tuesday 15");
  await mark(caio, clearing, "one item of the list another item");
  await mark(caio, clearing, "A quoted line of the page.");
  await mark(caio, clearing, "<b>raw</b> html stays as text.");
  await mark(caio, clearing, "raw html");
  await mark(rui, clearing, "Ação e reação, coração.");
  await mark(rui, clearing, "ação");
  await mark(rui, clearing, "Clearing");
  await mark(rui, clearing, "Later");
  await mark(rui, clearing, "card");
  await mark(rui, clearing, "Issuer");
  // Spaces of any kind count as one, and the case of a letter counts.
  await mark(rui, clearing, "sends   the\n\ttotals\u00a0in the  morning");
  await mark(rui, clearing, "  answers by noon.  ");
  await mark(rui, clearing, "SENDS THE FILES");
  await mark(rui, clearing, "sends the files at midnight");
  await mark(rui, clearing, "night. The", { prefix: "x".repeat(200), suffix: "y".repeat(200) });
  // With a note, and with a note that is not one.
  await mark(owner, clearing, "answers by noon", { note: "Is it noon in Brasília?" });
  await mark(owner, clearing, "in the morning", { note: "" });
  await mark(owner, clearing, "at night", { note: "<script>alert(1)</script> & \"quotes\" 😀\n\nsecond line" });
  await mark(owner, clearing, "The bank sends the files at night. The bank sends the totals", { note: "over others" });
  await on(clearing);
  await all();

  // The same words again, words inside words that are marked, and words that reach others.
  await mark(eva, clearing, "The bank");
  await mark(eva, clearing, "bank", { prefix: "The ", suffix: " sends the files" });
  await mark(eva, clearing, "bank sends the files at night. The bank sends");
  await mark(bia, clearing, "sends the files at night");
  await mark(bia, clearing, "files at night. The bank");
  await mark(caio, clearing, "the files");
  await on(clearing);

  // A document that is not a page, one that nobody wrote, and a page with nothing to mark.
  for (const [path, quote] of [
    ["concepts/map.mmd", "Issuer"], ["concepts/card.png", "card"], ["nothing.md", "words"], ["", "words"], ["concepts", "Clearing"], ["concepts/", "Clearing"], ["notes/Empty.md", "x"], ["notes/Empty.md", ""],
    ["notes/Title only.md", "Title only"], ["notes/Short.md", "word"], ["notes/Short.md", "words"], ["notes/short", "wor"], ["NOTES/SHORT.MD", "ord"], ["/notes/Short.md", "w"], ["home", "few words"], ["Home", "The wiki of payments"],
  ]) {
    await mark(eva, path, quote);
    await mark(bot, path, quote);
  }
  for (const path of ["concepts/map.mmd", "concepts/card.png", "nothing.md", "", "concepts", "notes/Empty.md", "notes/Short.md", "notes/short", "home", "HOME.MD", "/Home.md", " Home.md"]) await on(path);
  await all();

  // The limits: the words, what stands around them, and the note.
  await publish(owner, "A long page", write("notes/Long.md", `${"long words of a page ".repeat(150)}\n\n${"😀".repeat(1200)}\n`));
  const long = "long words of a page ".repeat(150);
  for (const quote of [long.slice(0, 1999), long.slice(0, 2000), long.slice(0, 2001), long.trim(), "😀".repeat(1000), "😀".repeat(1001), "x".repeat(20_000), "x".repeat(20_001)]) {
    await mark(eva, "notes/Long.md", quote, { note: `${quote.length} units` });
  }
  for (const note of ["n".repeat(2000), "n".repeat(2001), "😀".repeat(1000), "😀".repeat(1001), " ".repeat(3000), `  ${"n".repeat(1999)}  `]) await mark(bia, "notes/Long.md", "long words", { note });
  await mark(bia, "notes/Long.md", "words of", { prefix: "p".repeat(201) });
  await mark(bia, "notes/Long.md", "words of", { suffix: "s".repeat(201) });
  await mark(bia, "notes/Long.md", "words of", { prefix: "😀".repeat(100), suffix: "😀".repeat(101) });
  await on("notes/Long.md");

  // The note of a highlight, and its end, by whoever made it and by everyone else.
  const mine = (await ask("GET", "/api/highlights", owner)).json ?? [];
  const first = mine[0]?.id ?? mine[0]?.highlights?.[0]?.id ?? 1;
  await each("POST", `/api/highlights/${first}`, { note: "changed by someone" });
  await each("GET", `/api/highlights?path=${query(clearing)}`);
  for (const note of ["", " ", "n".repeat(2000), "n".repeat(2001), "😀".repeat(1001), "<img src=x onerror=alert(1)>", "a\u0000b", "  spaces around  "]) await ask("POST", `/api/highlights/${first}`, { ...owner, body: { note } });
  for (const id of ["0", "-1", "abc", "1.5", "1e2", "99999", "2147483647", "2147483648", "99999999999999999999", " 1", "1 ", "%31", "0x1", "１"]) {
    await ask("POST", `/api/highlights/${id}`, { ...owner, body: { note: "x" } });
    await ask("DELETE", `/api/highlights/${id}`, rui);
  }
  await each("DELETE", `/api/highlights/${first}`);
  await each("DELETE", `/api/highlights/${first}`);
  await on(clearing);
  await all();

  // A folder that closes: a highlight in it is kept, and shown to nobody who does not read it.
  await mark(eva, "staff/Pay.md", "The salary of each one");
  await mark(rui, "staff/Pay.md", "The salary of each one");
  await mark(bot, "staff/Pay.md", "salary");
  await on("staff/Pay.md");
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [made.Eva] } });
  await on("staff/Pay.md");
  await all();
  await each("POST", "/api/highlights", { path: "staff/Pay.md", quote: "is here" });
  const kept = (await ask("GET", `/api/highlights?path=${query("staff/Pay.md")}`, eva)).json?.mine?.[0]?.id ?? 0;
  await each("POST", `/api/highlights/${kept}`, { note: "from outside" });
  await on("staff/Pay.md");
  const rules = (await ask("GET", "/api/access", owner)).json?.closed ?? [];
  for (const rule of rules) await ask("DELETE", `/api/closed/${rule.id}`, owner);
  await on("staff/Pay.md");
  await all();

  // A page that changes under a highlight: the words move, change a little, and go away.
  await publish(eva, "Words before", write(clearing, CLEARING.replace("The bank sends the files", "Every day of the week. The bank sends the files"), await at(clearing)));
  await on(clearing);
  await publish(eva, "Other words", write(clearing, CLEARING.replace("sends the files at night", "sends the papers at night").replace("Ação e reação", "Reação e ação"), await at(clearing)));
  await on(clearing);
  await all();
  await publish(eva, "Almost nothing", write(clearing, "# Clearing\n\nThe bank answers by noon.\n", await at(clearing)));
  await on(clearing);
  await all();
  await publish(eva, "As it was", write(clearing, CLEARING, await at(clearing)));
  await on(clearing);

  // A page that moves, into a closed folder and out, and one that is deleted and written again.
  await publish(eva, "Move", move(clearing, "process/The clearing.md", await at(clearing)));
  await on(clearing);
  await on("process/The clearing.md");
  await mark(rui, clearing, "answers by noon");
  await mark(caio, "process/the clearing", "by noon");
  await all();
  await ask("POST", "/api/closed", { ...owner, body: { folder: "board", readers: [made.Bia] } });
  await publish(owner, "Into the closed folder", move("process/The clearing.md", "board/Clearing.md", await at("process/The clearing.md")));
  await on("board/Clearing.md");
  await on(clearing);
  await all();
  await publish(owner, "Out of the closed folder", move("board/Clearing.md", clearing, await at("board/Clearing.md")));
  await on(clearing);
  await publish(eva, "Delete", remove(clearing, await at(clearing)));
  await on(clearing);
  await all();
  await each("POST", "/api/highlights", { path: clearing, quote: "answers by noon" });
  await publish(eva, "Write where it was", write(clearing, "# Clearing\n\nA new page, where the bank answers by noon.\n"));
  await on(clearing);
  await all();
  await publish(eva, "A page becomes a diagram", move("notes/Short.md", "notes/Short.mmd", await at("notes/Short.md")));
  await on("notes/Short.mmd");
  await all();

  // At most 500 on a page for one person, and the next one is refused.
  const words = Array.from({ length: 502 }, (_, index) => `w${String(index).padStart(3, "0")}`);
  await publish(owner, "Many words", write("notes/Many.md", `${words.join(" , ")}\n`));
  for (const word of words.slice(0, 499)) await mark(bia, "notes/Many.md", word);
  await mark(bia, "notes/Many.md", words[499]);
  await mark(bia, "notes/Many.md", words[500]);
  await mark(bia, "notes/Many.md", words[0]);
  await mark(rui, "notes/Many.md", words[500]);
  await mark(bia, "Home.md", "few words");
  const many = await ask("GET", `/api/highlights?path=${query("notes/Many.md")}`, bia);
  await ask("GET", "/health", { note: `${many.json?.mine?.length} highlights, the last one is ${JSON.stringify(many.json?.mine?.at(-1))}` });
  await ask("DELETE", `/api/highlights/${many.json?.mine?.[0]?.id}`, bia);
  await mark(bia, "notes/Many.md", words[501]);
  await mark(bia, "notes/Many.md", words[500]);

  // A wiki that anybody reads: a visitor has no highlights, and sees what is popular.
  await ask("POST", "/api/visitors", { ...owner, body: { on: true } });
  await see("GET", `/api/highlights?path=${query("Home.md")}`);
  await see("GET", `/api/highlights?path=${query("staff/Pay.md")}`);
  await see("GET", "/api/highlights");
  await ask("POST", "/api/highlights", { body: { path: "Home.md", quote: "few words" } });
  await ask("POST", "/api/highlights/1", { body: { note: "x" } });
  await ask("DELETE", "/api/highlights/1");
  await ask("GET", "/api/highlights", { headers: { authorization: "Bearer lw_invented_invented_invented" } });
  await ask("POST", "/api/visitors", { ...owner, body: { on: false } });

  // Bodies that are not a highlight, by a person and by an agent.
  const bodies = [
    null, [], "x", 5, true, {}, { path: "Home.md" }, { quote: "few words" }, { path: 5, quote: "few words" }, { path: null, quote: "few words" }, { path: ["Home.md"], quote: "few words" },
    { path: "Home.md", quote: 5 }, { path: "Home.md", quote: null }, { path: "Home.md", quote: ["few words"] }, { path: "Home.md", quote: { quote: "few" } }, { path: "Home.md", quote: "" }, { path: "Home.md", quote: " " },
    { path: "Home.md", quote: "few words", prefix: 5 }, { path: "Home.md", quote: "few words", prefix: null }, { path: "Home.md", quote: "few words", suffix: [] }, { path: "Home.md", quote: "few words", suffix: null },
    { path: "Home.md", quote: "few words", note: 5 }, { path: "Home.md", quote: "few words", note: null }, { path: "Home.md", quote: "few words", note: ["x"] }, { path: "Home.md", quote: "few words", extra: { a: 1 } },
    { PATH: "Home.md", QUOTE: "few words" }, { path: "../Home.md", quote: "few words" }, { path: "a/../Home.md", quote: "few words" }, { path: "Home.md\u0000", quote: "few words" }, { path: "<script>alert(1)</script>", quote: "few words" },
    { path: "Home.md", quote: "few\u0000words" }, { path: `${"d/".repeat(200)}x.md`, quote: "x" }, { path: "n".repeat(5000), quote: "x" },
  ];
  for (const body of bodies) {
    await ask("POST", "/api/highlights", { ...rui, body });
    await ask("POST", "/api/highlights", { ...spy, body });
  }
  for (const body of [null, [], "x", {}, { note: 5 }, { note: null }, { note: ["x"] }, { note: { note: "x" } }, { NOTE: "x" }, { note: "x", extra: 1 }]) await ask("POST", `/api/highlights/${kept}`, { ...eva, body });
  for (const raw of ["", "{", "[1,2", "null", "true", "\"Home.md\"", "{\"path\":\"Home.md\",\"quote\":\"few\",\"quote\":\"words\"}", "\ufeff{\"path\":\"Home.md\",\"quote\":\"few words\"}", "{\"path\":\"Home.md\",\"quote\":\"few words\"} trailing"]) {
    await ask("POST", "/api/highlights", { ...rui, raw });
  }
  await ask("POST", "/api/highlights", { ...rui, headers: { "content-type": "text/plain" }, body: { path: "Home.md", quote: "few words" } });
  await ask("POST", "/api/highlights", { ...rui, headers: { "content-type": null }, body: { path: "Home.md", quote: "few words" } });
  await ask("POST", "/api/highlights", { ...rui, headers: { origin: "http://evil.test" }, body: { path: "Home.md", quote: "few words" } });
  await ask("DELETE", `/api/highlights/${kept}`, { ...rui, headers: { "sec-fetch-site": "cross-site" } });

  // The addresses take their methods, and nothing after them. A path is asked in every shape.
  for (const [method, path] of [
    ["PUT", "/api/highlights"], ["DELETE", "/api/highlights"], ["HEAD", "/api/highlights"], ["GET", "/api/highlights/"], ["GET", "/api/highlights/1"], ["PUT", "/api/highlights/1"], ["POST", "/api/highlights/1/note"],
    ["GET", "/api/Highlights"], ["GET", "/api/highlights?path="], ["GET", "/api/highlights?path"], ["GET", "/api/highlights?path=Home.md&path=staff/Pay.md"], ["GET", "/api/highlights?PATH=Home.md"], ["GET", "/api/highlights?path=%ZZ"],
    ["GET", "/api/highlights?path=Home.md%00"], ["GET", "/api/highlights?path=..%2FHome.md"], ["GET", "/api/highlights?path=home+md"], ["GET", "/api/highlights?other=1"], ["GET", "/api/highlights?path=%F0%9F%98%80"],
  ]) {
    await ask(method, path, rui);
  }

  // Someone whose access ended, and what the others see after it.
  await ask("DELETE", `/api/access/${made.Rui}`, owner);
  await ask("GET", "/api/highlights", rui);
  await ask("GET", `/api/highlights?path=${query("Home.md")}`, rui);
  await ask("POST", "/api/highlights", { ...rui, body: { path: "Home.md", quote: "few words" } });
  await on("staff/Pay.md");
  await all();
}
