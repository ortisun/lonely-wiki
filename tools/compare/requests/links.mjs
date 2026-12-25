// What a publication writes, row by row: sequences of changes that move what a link finds, and
// after each one the rows of `documents`, `revisions`, `edits`, `changes` and `links` as the
// database of the server holds them. `wiki.mjs` asks the addresses of the documents; this file
// reads the tables, since a link that names the wrong document shows in no answer but the
// graph.
//
// The sequences: a link to a page that is written later, by its path, by its name, by its
// title and by a path beside the page; two pages that share a name; a page that moves, a new
// page at the path it left, and the page that comes back; two pages that exchange their
// paths; a page deleted, restored and deleted again; a path that changes only its capitals and
// its accents; a change of a hundred edits, and another over the same hundred; a proposal that
// is approved after the wiki moved on, one that is joined and one that is in conflict; changes
// that are refused between changes that are not, so that the numbers that PostgreSQL gives
// are the same after them; and a deletion and a page written at the same path in one change.
// After each sequence a page with a link of every form is checked, by someone who sees all the
// wiki and by someone who does not: what it is told of its links is what the wiki finds then.
import { kept } from "../kept.mjs";

const query = (path) => encodeURIComponent(path);

export default async function links({ ask, ownerToken }) {
  const owner = { cookie: (await ask("POST", "/api/session", { body: { token: ownerToken } })).cookie };
  const access = async (name, kind, role, more = {}) => {
    const answer = await ask("POST", "/api/access", { ...owner, body: { name, kind, role, ...more } });
    if (kind === "agent") return { headers: { authorization: `Bearer ${answer.json.token}` } };
    return { cookie: (await ask("POST", "/api/session", { body: { token: answer.json.token } })).cookie };
  };
  const eva = await access("Eva", "person", "editor");
  const caio = await access("Caio", "person", "proposer");
  const bot = await access("bot", "agent", "proposer", { publish_under: ["drafts"] });
  const lia = await access("Lia", "person", "editor", { hidden: ["secret/"] });

  const write = (path, content, base_revision) => ({ action: "write", path, content, ...(base_revision === undefined ? {} : { base_revision }) });
  const move = (path, new_path, base_revision, content) => ({ action: "write", path, new_path, base_revision, ...(content === undefined ? {} : { content }) });
  const remove = (path, base_revision) => ({ action: "delete", path, base_revision });
  const publish = (who, message, ...edits) => ask("POST", "/api/changes", { ...who, body: { message, publish: true, edits } });
  const propose = (who, message, ...edits) => ask("POST", "/api/changes", { ...who, body: { message, publish: false, edits } });
  /** The revision that a document has now, as its history says. */
  const at = async (path) => (await ask("GET", `/api/history?path=${query(path)}`, owner)).json?.[0]?.id;

  const check = (who, ...edits) => ask("POST", "/api/check", { ...who, body: { edits } });

  /** The rows that the publications wrote, in the order of their numbers. */
  const rows = async (after) => {
    const tables = {
      documents: "select id, path, path_key, kind, title, tags, deleted, current_revision_id, review_on::text as review_on, md5(search::text) as search from documents order by id",
      revisions: "select id, document_id, change_id, action, path, kind, title, md5(content) as content from revisions order by id",
      edits: "select id, change_id, action, path, new_path, md5(content) as content, base_revision_id, revision_id from edits order by id",
      changes: "select id, status, author_id, message, decided_by, decided_at is not null as decided, note from changes order by id",
      links: "select id, from_id, target, relation, to_id from links order by id",
    };
    const said = [];
    for (const [name, sql] of Object.entries(tables)) {
      const found = await kept(sql);
      said.push(`${name} ${found.length}: ${found.map((row) => Object.values(row).map((value) => (value === null ? "-" : Array.isArray(value) ? `[${value.join(",")}]` : String(value))).join("|")).join("; ")}`);
    }
    // One request for each table: a line of the comparison shows at most 2,000 characters of an answer, and a note is whole.
    for (const line of said) await ask("GET", "/health", { note: `after ${after}: ${line}` });
    // What a new page would be told of its links now, at the root and in a folder, by who sees all and by who does not.
    const probe = "[[b]] [[B.md]] [[c]] [[sub/c]] [[Bee]] [[Título Único]] [[Wasp]] [[b2]] [[moved/b2]] [[far/away/B3]] [[x]] [[y]] [[z]] [[acao]] [[Ação.md]] [[plan]] [[secret/plan]] [[Hub]] [[ring/hub]] [[Ring 3]] [[Page 001]] [[later 2]] [[a]] [[over/b]] [[n]] [[join]] [[new page]] [[ghost]] ![[dot.png]] [[index]]\n";
    await check(owner, write("probe.md", probe), write("sub/probe.md", probe));
    await check(lia, write("probe.md", probe), write("ring/probe.md", probe));
  };

  // A link to a page that is written later: by its path, its name, its title, beside the page and from the root.
  await publish(owner, "A page that waits for others",
    write("Home.md", "# Home\n\n[[b]] [[B.md]] [[sub/c]] [[/sub/c.md]] [[Título Único]] [[titulo unico]] [[ghost]] ![[pictures/dot.png]] [[c]] [[ b ]] [[#here]] [[b#part|the b]]\n"),
    write("sub/Index.md", "---\ntitle: The index\nrelated: \"[[b]]\"\n---\n# Index\n\n[[c]] [[Home]] [[../Home]] [[sub/c]] [[index]] [[The index]]\n"));
  await rows("the first pages");
  await publish(owner, "The page b", write("b.md", "# Bee\n\n[[Home]] [[home.md]] [[HOME]]\n"));
  await rows("b");
  await publish(owner, "The page c, with a title", write("sub/c.md", "---\ntitle: Título Único\n---\nText [[b]] [[c]] [[Index]]\n"));
  await rows("sub/c");
  await publish(eva, "A picture", write("pictures/dot.png", "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="));
  await rows("the picture");

  // Two pages that share a name: a link by the name finds neither, and finds one again when the other goes.
  await publish(owner, "A second c", write("other/c.md", "# Other c\n\n[[c]] [[sub/c]] [[Bee]]\n"));
  await rows("a second c");
  await publish(owner, "A third with the title of the first", write("third.md", "---\ntitle: Bee\n---\n[[Bee]] [[b]]\n"));
  await rows("a title that two pages have");
  await publish(owner, "The second c goes", remove("other/c.md", await at("other/c.md")));
  await rows("the second c deleted");
  await publish(owner, "The third takes another title", write("third.md", "---\ntitle: Wasp\n---\n[[Bee]] [[b]] [[wasp]]\n", await at("third.md")));
  await rows("the third retitled");

  // A page moves: the links follow it by the path it had. A new page at that path takes them, and gives them back.
  await publish(owner, "b moves", move("b.md", "moved/b2.md", await at("b.md")));
  await rows("b moved");
  await publish(owner, "A new b", write("b.md", "# New bee\n\n[[b2]] [[moved/b2]] [[Home]]\n"));
  await rows("a new b");
  await publish(owner, "The new b goes", remove("b.md", await at("b.md")));
  await rows("the new b deleted");
  await publish(owner, "b2 moves again, with another content", move("moved/b2.md", "far/away/B3.md", await at("moved/b2.md"), "# Bee three\n\n[[Home]] [[c]] [[../../Home]]\n"));
  await rows("b2 moved to far/away");
  await publish(owner, "b3 comes back to the first path", move("far/away/B3.md", "b.md", await at("far/away/B3.md")));
  await rows("b3 back at b.md");
  await publish(owner, "Only the capitals and the accents change", move("b.md", "B.md", await at("b.md")), write("Ação.md", "# Ação\n\n[[acao]] [[AÇÃO.md]] [[b]]\n"));
  await rows("capitals");
  await publish(owner, "The accents go", move("Ação.md", "Acao.md", await at("Ação.md")));
  await rows("accents");

  // Two pages exchange their paths in one change, and a third takes the place of a fourth.
  await publish(owner, "Two pages to exchange", write("x.md", "# X\n\n[[y]]\n"), write("y.md", "# Y\n\n[[x]]\n"), write("z.md", "[[x]] [[y]] [[X]] [[Y]]\n"));
  await rows("x, y and z");
  await publish(owner, "x and y exchange their paths", move("x.md", "y.md", await at("x.md")), move("y.md", "x.md", await at("y.md")));
  await rows("x and y exchanged");
  await publish(owner, "A ring of three", move("x.md", "y.md", await at("x.md")), move("y.md", "z.md", await at("y.md")), move("z.md", "x.md", await at("z.md")));
  await rows("a ring of three");
  await publish(owner, "One moves where another was deleted", remove("y.md", await at("y.md")), move("z.md", "Y.md", await at("z.md"), "[[x]] [[y]] moved over\n"));
  await rows("a move over a deletion");

  // A page deleted, restored, deleted again and written again: one document, one history.
  const first = await at("sub/c.md");
  await publish(owner, "c goes", remove("sub/c.md", first));
  await rows("c deleted");
  await ask("POST", `/api/revisions/${first}/restore`, owner);
  await rows("c restored");
  await ask("POST", `/api/revisions/${first}/restore`, owner);
  await publish(owner, "c goes again", remove("sub/c.md", await at("sub/c.md")));
  await publish(owner, "c is written again", write("sub/C.md", "---\ntitle: Another title\n---\n[[Título Único]] [[b]]\n"));
  await rows("c written again");
  await ask("POST", `/api/revisions/${first}/restore`, eva);
  await rows("the first c restored over the last");
  await ask("POST", "/api/revisions/999999/restore", owner);
  const deletion = (await ask("GET", `/api/history?path=${query("other/c.md")}`, owner)).json?.[0]?.id;
  await ask("POST", `/api/revisions/${deletion}/restore`, owner);
  await ask("POST", `/api/revisions/${(await kept("select max(id) as id from revisions where path = 'other/c.md' and action = 'write'"))[0].id}/restore`, owner);
  await rows("the second c restored");

  // What is refused consumes numbers too: the changes after it have the same numbers in both servers.
  await publish(owner, "A base that is not the current one, in the same place", write("Home.md", "# Home\n\nOther words\n", 1));
  await publish(owner, "No base", write("Home.md", "# Home\n\nOther words\n"));
  await publish(owner, "Nothing changes", write("Acao.md", "# Ação\n\n[[acao]] [[AÇÃO.md]] [[b]]\n", await at("Acao.md")));
  await publish(owner, "Two at one path", write("dup/a.md", "one"), move("x.md", "dup/A.md", await at("x.md")));
  await publish(owner, "A path that another page has", move("x.md", "Home.md", await at("x.md")));
  await publish(owner, "A document that is not there", remove("nothing.md", 3));
  await publish(owner, "A drawing that is not one", write("bad.excalidraw", "not json"), write("good.md", "[[bad]]"));
  await publish(caio, "A proposer publishes", write("drafts/p.md", "p"));
  await publish(bot, "An agent publishes outside its folder", write("elsewhere/p.md", "p"));
  await publish(bot, "An agent publishes in its folder", write("drafts/bot.md", "# Bot\n\n[[Home]] [[p]] [[ghost]]\n"));
  await publish(owner, "One edit changes and one does not", write("Acao.md", "# Ação\n\n[[acao]] [[AÇÃO.md]] [[b]]\n", await at("Acao.md")), write("after.md", "[[bot]] [[drafts/bot]]\n"));
  await rows("what was refused");

  // A proposal that is approved after the wiki moved on: joined where it can be, refused where it cannot.
  const home = await at("Home.md");
  const proposal = (await propose(caio, "Caio adds a line at the end", write("Home.md", "# Home\n\n[[b]] [[B.md]] [[sub/c]] [[/sub/c.md]] [[Título Único]] [[titulo unico]] [[ghost]] ![[pictures/dot.png]] [[c]] [[ b ]] [[#here]] [[b#part|the b]]\n\nA line of Caio with [[new page]].\n", home), write("new page.md", "# New page\n\n[[Home]]\n"))).json?.id;
  const conflict = (await propose(caio, "Caio changes the title", write("Home.md", "# The home of Caio\n\n[[b]]\n", home))).json?.id;
  const move_proposed = (await propose(bot, "The bot moves b", move("B.md", "bees/B.md", await at("B.md")))).json?.id;
  const stale = (await propose(caio, "Caio deletes what will change", remove("after.md", await at("after.md")))).json?.id;
  await publish(owner, "A page to join", write("join.md", "one\n\ntwo\n\nthree\n\nfour\n\nfive [[b]]\n"));
  const start = await at("join.md");
  const joined = (await propose(caio, "Caio changes the end", write("join.md", "one\n\ntwo\n\nthree\n\nfour\n\nfive [[b]] [[Home]] [[join later]]\n", start), write("join later.md", "[[join]]\n"))).json?.id;
  await rows("five proposals");
  await publish(eva, "Eva changes the title meanwhile", write("Home.md", "# The home\n\n[[b]] [[B.md]] [[sub/c]] [[/sub/c.md]] [[Título Único]] [[titulo unico]] [[ghost]] ![[pictures/dot.png]] [[c]] [[ b ]] [[#here]] [[b#part|the b]]\n", home));
  await publish(eva, "Eva changes b meanwhile", write("B.md", "# Bee\n\n[[Home]] [[home.md]] [[HOME]] and more\n", await at("B.md")));
  await publish(eva, "Eva changes after.md meanwhile", write("after.md", "[[bot]] [[drafts/bot]] and more\n", await at("after.md")));
  await publish(eva, "Eva changes the start of the page to join", write("join.md", "ONE [[x]]\n\ntwo\n\nthree\n\nfour\n\nfive [[b]]\n", start));
  for (const id of [proposal, conflict, move_proposed, stale, joined]) await ask("GET", `/api/changes/${id}`, owner);
  await ask("POST", `/api/changes/${joined}/approve`, { ...eva, body: { note: "the two were joined" } });
  await rows("a proposal joined with what Eva wrote");
  await publish(owner, "The owner writes over the first version, in the middle", write("join.md", "one\n\ntwo\n\nTHREE [[y]]\n\nfour\n\nfive [[b]]\n", start));
  await publish(owner, "The owner writes over the first version, where Eva wrote", write("join.md", "uno\n\ntwo\n\nthree\n\nfour\n\nfive [[b]]\n", start));
  await ask("POST", `/api/changes/${proposal}/approve`, { ...caio, body: { note: "mine" } });
  await ask("POST", `/api/changes/${proposal}/approve`, { ...eva, body: { note: "  joined  " } });
  await rows("the proposal joined");
  await ask("POST", `/api/changes/${proposal}/approve`, { ...eva, body: { note: "again" } });
  await ask("POST", `/api/changes/${conflict}/approve`, { ...eva, body: { note: "in conflict" } });
  await ask("POST", `/api/changes/${move_proposed}/approve`, { ...owner, body: { note: "moved with what Eva wrote" } });
  await ask("POST", `/api/changes/${stale}/approve`, { ...owner, body: { note: "stale" } });
  await ask("POST", `/api/changes/${conflict}/reject`, { ...eva, body: { note: "no" } });
  await ask("POST", `/api/changes/${stale}/reject`, { ...owner, body: { note: "no" } });
  await rows("the proposals decided");
  // A proposal that brings what the wiki has by now: its edit does nothing when it is approved.
  const same = (await propose(caio, "Caio writes what Eva will write", write("after.md", "[[bot]] and the end\n", await at("after.md")), write("late.md", "late [[after]]\n"))).json?.id;
  await publish(eva, "Eva writes it first", write("after.md", "[[bot]] and the end\n", await at("after.md")));
  await ask("POST", `/api/changes/${same}/approve`, { ...owner, body: { note: "half of it was there" } });
  await rows("a proposal with an edit that does nothing");

  // What a reader of a closed folder is told about a link into it, and what the table holds.
  await publish(owner, "A closed folder", write("secret/plan.md", "# Plan\n\n[[Home]] [[open]]\n"), write("open.md", "# Open\n\n[[plan]] [[secret/plan]]\n"));
  await check(lia, write("lia.md", "[[plan]] [[secret/plan]] [[open]] [[Home]]\n"));
  await publish(lia, "Lia links to what she does not see", write("lia.md", "[[plan]] [[secret/plan]] [[open]] [[Home]]\n"));
  await publish(lia, "Lia writes in the closed folder", write("secret/lia.md", "x"));
  await publish(owner, "The plan moves out", move("secret/plan.md", "plan.md", await at("secret/plan.md")));
  await rows("a closed folder");

  // A deletion and a page at the same path in one change, in both orders.
  await publish(owner, "Pages to delete and to write over", write("over/a.md", "# A\n"), write("over/b.md", "# B\n"), write("over/links.md", "[[a]] [[b]] [[over/a]] [[over/b]] [[n]]\n"));
  await publish(owner, "A deletion, then a new page that moves to that path", remove("over/a.md", await at("over/a.md")), move("over/n.md", "over/a.md", undefined, "# N at a\n"));
  await rows("a deletion and then a page at its path");
  await publish(owner, "A new page that moves to a path, then the deletion of the page there", move("over/m.md", "over/b.md", undefined, "# M at b\n"), remove("over/b.md", await at("over/b.md")));
  await rows("a page at a path and then the deletion");
  await publish(owner, "The wiki still writes", write("over/links.md", "[[a]] [[b]] [[over/a]] [[over/b]] [[n]] [[m]]\n", await at("over/links.md")));
  await rows("after both orders");

  // A change of a hundred edits: a ring of pages that link to the next and to a hub, then all of them again, then the hub moves.
  const name = (index) => `ring/Page ${String(index).padStart(3, "0")}.md`;
  const page = (index, more = "") => `---\ntitle: Ring ${index}\ntags: [ring, t${index % 7}]\n---\n# Ring ${index}\n\n[[Page ${String((index + 1) % 99).padStart(3, "0")}]] [[Hub]] [[ring/hub]] [[Ring ${(index + 50) % 99}]] [[later ${index % 5}]]${more}\n`;
  const ring = Array.from({ length: 99 }, (_, index) => write(name(index), page(index)));
  await publish(owner, "A hundred pages", write("ring/Hub.md", "# Hub\n\n[[Page 000]] [[Ring 98]]\n"), ...ring);
  await rows("a hundred pages");
  await publish(owner, "A hundred and one", write("ring/Hub2.md", "x"), write("ring/Hub.md", "y", await at("ring/Hub.md")), ...ring);
  const revisions = Object.fromEntries((await kept("select path, current_revision_id as id from documents where not deleted and path like 'ring/%'")).map((row) => [row.path, row.id]));
  await publish(owner, "The hundred again, half of them changed",
    write("ring/Hub.md", "# Hub\n\n[[Page 000]] [[Ring 98]] [[later 1]]\n", revisions["ring/Hub.md"]),
    ...Array.from({ length: 99 }, (_, index) => write(name(index), page(index, index % 2 ? " changed [[Hub]]" : ""), revisions[name(index)])));
  await rows("the hundred again");
  await publish(owner, "The hub moves", move("ring/Hub.md", "center/The hub.md", await at("ring/Hub.md")));
  await rows("the hub moved");
  await publish(owner, "Pages that were waited for", ...Array.from({ length: 5 }, (_, index) => write(`late/later ${index}.md`, `# Later ${index}\n\n[[Ring ${index}]] [[hub]]\n`)));
  await rows("the pages that were waited for");
  // Without the revisions that were read, and then with the ones of before the last change: both are refused.
  await publish(owner, "Half of the ring goes, with no revision", ...Array.from({ length: 49 }, (_, index) => remove(name(index * 2 + 1))));
  await publish(owner, "Half of the ring goes, with old revisions", ...Array.from({ length: 49 }, (_, index) => remove(name(index * 2 + 1), revisions[name(index * 2 + 1)])));
  const now = Object.fromEntries((await kept("select path, current_revision_id as id from documents where not deleted and path like 'ring/%'")).map((row) => [row.path, row.id]));
  await publish(owner, "Half of the ring goes and a quarter moves, with the revisions",
    ...Array.from({ length: 49 }, (_, index) => remove(name(index * 2 + 1), now[name(index * 2 + 1)])),
    ...Array.from({ length: 25 }, (_, index) => move(name(index * 4), `spokes/S${index}.md`, now[name(index * 4)])));
  await rows("half of the ring deleted and a quarter moved");
  await ask("GET", "/api/changes", owner);
  await ask("GET", "/api/documents", owner);
}
