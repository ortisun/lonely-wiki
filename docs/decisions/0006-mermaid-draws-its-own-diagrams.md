# 6. Mermaid draws its own diagrams

Accepted on 2026-12-23. The owner asked that the wiki draw Mermaid in its latest versions.

**Before.** A Mermaid diagram was drawn by lonely-chart, inside a story of one scene that the server wrote around it. No second drawing library entered, and the wiki drew only what lonely-chart reads of Mermaid: flowcharts and sequence diagrams. A class diagram or a state diagram was refused.

**Now.** The package `mermaid`, version 13.0.0, under the MIT license, draws a Mermaid diagram in the browser and checks it in the server. The packages it brings are under the MIT, BSD 3-Clause and ISC licenses, listed in its `THIRD_PARTY_NOTICES`.

*   Every kind of diagram that Mermaid knows is drawn, in a document `name.mmd` and in a block of code named `mermaid` in a page, as other wikis do.
*   lonely-chart still tells a flowchart or a sequence diagram part by part, in a story that names the document. That is its work, and the two do not compete.
*   The version is exact, as every dependency of the wiki. A new version of Mermaid enters by changing the number in `apps/web/package.json` and in `apps/server/package.json` and running `pnpm check`: the tests draw the example and refuse a wrong diagram, so a version that reads the language in another way is seen. Since 2026-12-25 the second number is in `packages/engine/package.json`, where the server takes its Mermaid from, and `node tools/fixtures/engine.mjs` writes again what the tests of the server expect of it ([decision 13](0013-three-libraries-run-in-an-interpreter-inside-the-server.md)).

**Why this version.** Mermaid 13 draws without a browser and without the HTML of the author: a label is text and what it writes carries no script. Earlier versions drew labels as HTML and needed a cleaner between the diagram and the page. The same library runs in the server, so a wrong diagram is refused where it is saved and an agent reads the line.

**What it costs.** The screens grow by the kinds of diagram, each loaded when one is on the screen. Mermaid keeps its own look and its own font, Arimo or Arial, because it measures the text with the tables of that font: the font of the wiki would cut the words. HTML inside a label is shown as written. A callback of `click` does nothing.
