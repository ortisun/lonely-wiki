// A text that is being written, drawn as a page at `POST /api/preview`: the Markdown, the
// links and the embeds that whoever asks may follow, the colors of code, the formulas and the
// diagrams. The texts are every case of tools/fixtures/pages, the pages of examples/payments
// and some that name the documents of this wiki, asked by people of different roles, before
// and after a folder is closed. Then bodies that are wrong in every shape.
//
// An answer is compared whole: the lines of the comparison keep the first 2,000 characters of
// one, so the fingerprint of a longer answer goes into the note of a request that follows it.
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { join, relative, resolve } from "node:path";

const root = resolve(import.meta.dirname, "../../..");
const example = (path) => readFileSync(join(root, "examples/payments", path));
const PIXEL = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
const PDF = Buffer.from("%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n", "latin1").toString("base64");

/** The cases of tools/fixtures/pages: `=== name` starts one, `→` is a tab and `␠` a space. */
function written() {
  const folder = join(root, "tools/fixtures/pages");
  const cases = [];
  for (const file of readdirSync(folder).filter((name) => name.endsWith(".txt")).sort()) {
    for (const part of readFileSync(join(folder, file), "utf8").split(/^=== /m).slice(1)) {
      const end = part.indexOf("\n");
      cases.push({ name: `${file}: ${part.slice(0, end)}`, content: part.slice(end + 1).replace(/\n$/, "").replaceAll("→", "\t").replaceAll("␠", " ") });
    }
  }
  return cases;
}

/** Every Markdown file under a folder of the repository. */
function pages(folder) {
  const found = [];
  const walk = (at) => {
    for (const entry of readdirSync(at, { withFileTypes: true })) {
      if (entry.isDirectory()) walk(join(at, entry.name));
      else if (entry.name.endsWith(".md")) found.push(join(at, entry.name));
    }
  };
  walk(join(root, folder));
  return found.sort().map((file) => ({ name: relative(root, file), content: readFileSync(file, "utf8") }));
}

export default async function preview({ ask, ownerToken }) {
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const access = async (name, kind, role) => {
    const made = await ask("POST", "/api/access", { ...owner, body: { name, kind, role } });
    return { headers: { authorization: `Bearer ${made.json.token}` } };
  };
  const people = { owner, eva: await access("Eva", "person", "editor"), caio: await access("Caio", "person", "proposer"), rui: await access("Rui", "person", "reader"), bot: await access("bot", "agent", "reader"), nobody: {} };
  const draw = async (who, body, note = "") => {
    const answer = await ask("POST", "/api/preview", { ...who, body, note });
    if (answer.text.length > 2000) await ask("HEAD", "/health", { note: `the whole answer before this: ${createHash("sha256").update(answer.text).digest("hex")}` });
    return answer;
  };
  const each = async (body) => {
    for (const [name, who] of Object.entries(people)) await draw(who, body, `as ${name}`);
  };

  // A wiki with nothing in it: every link is one to a page that nobody wrote.
  const links = "# Links\n\n[[Clearing]], [[finance/Clearing|by its path]], [[Clearing#How it settles]], [[Olá mundo]], [[Pay]], [[Nothing here]] and [[#Links]].\n\n![[logo.png]] ![[report.pdf]] ![[flow]] ![[flow.mmd]] ![[sketch]] ![[net]] ![[process]] ![[story]] ![[Clearing]] ![[Pay]] ![[Nothing]]\n";
  await each({ path: "notes/New.md", content: links });

  const write = (path, content) => ({ action: "write", path, content });
  await ask("POST", "/api/changes", {
    ...owner,
    body: {
      message: "Fill", publish: true, edits: [
        write("finance/Clearing.md", "# Clearing\n\n## How it settles\n\nThe card network adds up what each bank owes the others.\n"),
        write("guides/Olá mundo.md", "---\ntitle: \"Olá, mundo & <amigos>\"\n---\nBom dia.\n"),
        write('art/logo "big" <1>.png', PIXEL),
        write("art/logo.png", PIXEL),
        write("files/report.pdf", PDF),
        write("files/Retries.csv", example("decisions/Retries in the first week.csv").toString("base64")),
        write("diagrams/flow.mmd", example("diagrams/The states of a payment.mmd").toString("utf8")),
        write("drawings/sketch.excalidraw", example("diagrams/Who talks to whom.excalidraw").toString("utf8")),
        write("drawings/net.drawio", example("diagrams/systems.drawio").toString("utf8")),
        write("processes/process.bpmn", example("diagrams/authorization.bpmn").toString("utf8")),
        write("stories/story.lcl", example("diagrams/payment-story.lcl").toString("utf8")),
        write("staff/Pay.md", "# Pay\n\nWhat each bank pays its people.\n"),
        write("staff/chart.mmd", "flowchart LR\n  boss --> ana\n"),
        write("notes/Clearing.md", "# Clearing, the note\n"),
        write("Home.md", "# Home\n"),
      ],
    },
  });
  await ask("GET", "/api/documents", owner);

  // The same text from different places of the wiki: a name is looked for near the page first.
  for (const path of ["notes/New.md", "notes/Clearing.md", "finance/New.md", "staff/New.md", "New.md", "", "nowhere/deep/New.md", "../x.md", "NOTES/new.MD", "x.mmd", `${"p".repeat(1000)}.md`]) {
    await draw(owner, { path, content: links });
  }
  await each({ path: "notes/New.md", content: links });
  await ask("POST", "/api/closed", { ...owner, body: { folder: "staff", readers: [] } });
  await each({ path: "notes/New.md", content: links });
  await each({ path: "staff/New.md", content: "[[Pay]] ![[chart.mmd]] [[chart]]\n" });

  // Every case that the fixtures of the pages are made of, and the pages of the example.
  for (const { name, content } of [...written(), ...pages("examples")]) await draw(owner, { path: "notes/New.md", content }, name);
  // The longest pages of the documentation, and a text of 300 kB.
  for (const { name, content } of pages("docs").filter((page) => page.content.length > 20_000)) await draw(owner, { path: "docs/New.md", content }, name);
  await draw(owner, { path: "notes/Long.md", content: "A line with a [[Clearing]], `code`, $a^2$ and https://example.com/a?b=c.\n\n".repeat(4000) }, "a text of 300 kB");
  await draw(owner, { path: "notes/Code.md", content: Array.from({ length: 60 }, (_, index) => `\`\`\`${["ts", "rust", "python", "sql", "nothing-known", ""][index % 6]}\nconst value${index} = "<b>${index}</b>"; // ${index}\n\`\`\`\n\n$$\n\\frac{${index}}{x_{${index}}}\n$$\n`).join("\n") }, "sixty blocks of code and sixty formulas");

  // Who may ask, and how.
  await ask("GET", "/api/preview", owner);
  await ask("HEAD", "/api/preview", owner);
  await ask("PUT", "/api/preview", { ...owner, body: { path: "a.md", content: "x" } });
  await ask("POST", "/api/preview/", { ...owner, body: { path: "a.md", content: "x" } });
  await ask("POST", "/api/preview?path=a.md&content=x", owner);
  await ask("POST", "/api/preview", { ...owner, body: { path: "a.md", content: "x" }, headers: { origin: "https://elsewhere.example" } });
  await ask("POST", "/api/preview", { ...owner, raw: "path=a.md&content=x", headers: { "content-type": "application/x-www-form-urlencoded" } });

  // Bodies that are not a text to draw. Half of a character written as `\ud83d` is not sent:
  // Node reads it and the Rust server refuses it as not JSON, at every address
  // (docs/server-in-rust.md, "Where the two servers differ today").
  for (const body of [null, [], "x", 5, {}, { path: "a.md" }, { content: "x" }, { path: 5, content: "x" }, { path: "a.md", content: 5 }, { path: null, content: null }, { path: [], content: {} }, { path: "a.md", content: "x", more: true }, { path: "", content: "" }, { path: "a\u0000b.md", content: "a\u0000b" }, { path: "a.md", content: "\ufeff# With a mark\n" }, { path: "a.md", content: "\r\n# Lines of Windows\r\n\r\ntext\r\n" }]) {
    await draw(owner, body);
  }
  for (const raw of ["", "{", "null", "[1,2", '{"path":"a.md","content":"x"}x', '{"path":"a.md","content":"x","content":"# The second wins"}', '\ufeff{"path":"a.md","content":"# After a mark"}']) {
    await ask("POST", "/api/preview", { ...owner, raw });
  }
}
