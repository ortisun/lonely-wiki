// The stories of lonely-chart through the wiki: `POST /api/story` for a story that someone
// writes, `GET /api/story` for one that is published, the page at `GET /render/{hash}`, and a
// change with a story that draws documents of the wiki.
//
// Both servers find the command line of lonely-chart in `LONELY_CHART_BIN`, when the person
// who runs `pnpm compare` set it: then each one builds the stories in its own folder, and the
// pages are compared. Without it both keep a story unchecked, and that is what is compared.
// tools/compare/requests/stories.mjs asks the page of a story that was put there by hand.
const told = (source) => `lcl: 1.0\ndocument: {id: t, title: Told, language: en}\nmodel: {entities: [{id: a, title: A}]}\nviews: [{id: v, kind: mermaid, source: ${source}, appearances: [{entity: a, node: a}]}]\nstories: [{id: main, scenes: [{id: s, view: v}]}]\n`;
const xml = `<?xml version="1.0" encoding="UTF-8"?>
<lcl xmlns="https://github.com/ortisun/lonely-chart/lcl/1.0" version="1.0">
  <!-- [[flow.mmd]] -->
  <document id="x" title="In XML" language="en"/>
  <model><entities><entity id="a" title="A"/></entities></model>
  <views><mermaid id="v" source="flow.mmd"><appearances><appearance entity="a" node="a"/></appearances></mermaid></views>
  <stories><story id="main"><scenes><scene id="s" view="v"/></scenes></story></stories>
</lcl>
`;

export const env = process.env.LONELY_CHART_BIN ? { LONELY_CHART_BIN: process.env.LONELY_CHART_BIN } : {};

export default async function story({ ask, base, ownerToken }) {
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const access = async (name, kind, role) => {
    const made = await ask("POST", "/api/access", { ...owner, body: { name, kind, role } });
    return { headers: { authorization: `Bearer ${made.json.token}` } };
  };
  const people = { owner, eva: await access("Eva", "person", "editor"), rui: await access("Rui", "person", "reader"), bot: await access("bot", "agent", "reader"), nobody: {} };
  const save = (...edits) => ask("POST", "/api/changes", { ...owner, body: { message: "x", publish: true, edits } });
  const write = (path, content, base_revision) => ({ action: "write", path, content, base_revision });
  const at = async (path) => (await ask("GET", `/api/history?path=${encodeURIComponent(path)}`, owner)).json?.[0]?.id;
  const page = async (built) => {
    if (built.json?.hash) await ask("GET", `/render/${built.json.hash}`, owner);
  };

  // A story that someone writes, before any document exists.
  await page(await ask("POST", "/api/story", { ...owner, body: { path: "alone.lcl", content: told("flow.mmd") } }));
  await ask("POST", "/api/story", { ...owner, body: { path: "wrong.lcl", content: "lcl: 1.0\nfoo" } });
  await ask("POST", "/api/story", { ...owner, body: { path: "not a story.md", content: "# A page\n" } });
  await ask("POST", "/api/story", { ...owner, body: { path: "", content: "" } });
  for (const body of [null, [], {}, { path: "a.lcl" }, { content: "x" }, { path: 5, content: "x" }, { path: "a.lcl", content: 5 }, { path: "a.lcl", content: "x".repeat(1024 * 1024 + 1) }]) await ask("POST", "/api/story", { ...owner, body });
  await ask("POST", "/api/story", { ...owner, raw: "{" });
  for (const path of ["", "nothing.lcl", "d/s.lcl"]) await ask("GET", `/api/story?path=${encodeURIComponent(path)}`, owner);
  await ask("GET", "/api/story", owner);

  // A story and its drawing in one change, and the story alone.
  await save(write("d/s.lcl", told("flow.mmd")));
  await save(write("s.lcl", "lcl: 1.0\nfoo"));
  await save(write("d/s.lcl", told("flow.mmd")), write("d/flow.mmd", "flowchart LR\n a --> b\n"));
  for (const [name, who] of Object.entries(people)) {
    await page(await ask("GET", "/api/story?path=d/s.lcl", { ...who, note: `as ${name}` }));
    await ask("POST", "/api/story", { ...who, body: { path: "d/s.lcl", content: told("flow.mmd") }, note: `as ${name}` });
  }
  await ask("GET", "/api/story?path=d/flow.mmd", owner);
  await ask("GET", "/api/story?path=D/S", owner);
  // The links of the graph come in the order of the database, which names none: see wiki.mjs.
  const drawn = await fetch(`${base}/api/graph`, { headers: { cookie: owner.cookie } }).then((answer) => answer.json());
  drawn.edges.sort((a, b) => a.from - b.from || a.to - b.to || a.relation.localeCompare(b.relation));
  await ask("HEAD", "/api/graph", { ...owner, note: JSON.stringify(drawn) });

  // The drawing changes, and moves: the story is built again, and plays where the drawing went.
  const flow = await at("d/flow.mmd");
  await ask("POST", "/api/check", { ...owner, body: { edits: [write("d/flow.mmd", "flowchart LR\n z --> b\n", flow)] } });
  await ask("POST", "/api/check", { ...owner, body: { edits: [{ action: "delete", path: "d/flow.mmd", base_revision: flow }] } });
  await ask("POST", "/api/check", { ...owner, body: { edits: [write("d/flow.mmd", "flowchart LR\n a --> c\n", flow)] } });
  await save(write("d/flow.mmd", "flowchart LR\n a --> c\n", flow));
  await page(await ask("GET", "/api/story?path=d/s.lcl", owner));
  await save({ action: "write", path: "d/flow.mmd", new_path: "elsewhere/way.mmd", base_revision: await at("d/flow.mmd") });
  await page(await ask("GET", "/api/story?path=d/s.lcl", owner));

  // A story in XML, and a story whose drawing a person may not read.
  await save(write("x.lcl.xml", xml), write("flow.mmd", "flowchart LR\n a --> b\n"));
  await ask("GET", "/api/story?path=x.lcl.xml", owner);
  await save(write("people/org.mmd", "flowchart LR\n a --> ana\n"), write("o.lcl", told("org.mmd")));
  await ask("POST", "/api/closed", { ...owner, body: { folder: "people", readers: [] } });
  for (const [name, who] of Object.entries(people)) await ask("GET", "/api/story?path=o.lcl", { ...who, note: `as ${name}` });
  await ask("POST", "/api/story", { ...people.eva, body: { path: "mine.lcl", content: told("org.mmd") } });

  // A visitor of a wiki that anybody reads gets the published story, and sends none.
  await ask("POST", "/api/visitors", { ...owner, body: { on: true } });
  await page(await ask("GET", "/api/story?path=d/s.lcl"));
  await ask("GET", "/api/story?path=o.lcl");
  await ask("POST", "/api/story", { body: { path: "d/s.lcl", content: told("flow.mmd") } });
}
