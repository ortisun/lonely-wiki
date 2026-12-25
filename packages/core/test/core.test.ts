import { deflateRawSync } from "node:zlib";
import { describe, expect, it } from "vitest";

import { BLOCK_KINDS, Resolver, blockKind, checkPath, diagramBlock, diagramBlocks, extract, filesOfStory, kindOf, linksInText } from "../src/index.ts";

describe("paths", () => {
  it("keeps a path inside the wiki", () => {
    expect(checkPath("/payments/Cycle.md")).toEqual({ path: "payments/Cycle.md" });
    for (const bad of ["", "../x.md", "a//b.md", "a/.git/x.md", "a\\b.md", "a/b", "a/b.exe", "a/b.md/../../c.md"]) {
      expect(checkPath(bad), bad).toHaveProperty("problem");
    }
  });
});

describe("pages", () => {
  it("reads the title, the tags, links, embeds and typed relations", () => {
    const found = extract("page", "pay.md", [
      "---", "title: Payment cycle", "tags: [payments, core]", 'depends-on: "[[Settlement]]"',
      "part-of: [[Platform]]", "see:", '  - "[[A]]"', '  - "[[B|the second]]"', "---",
      "Starts in [[Authorization#Rules|the rules]].", "", "![[flow.bpmn]]", "",
      "`[[not a link]]`", "", "```", "[[nor this]]", "```", "",
    ].join("\n"));
    expect(found.problems).toEqual([]);
    expect(found.title).toBe("Payment cycle");
    expect(found.tags).toEqual(["payments", "core"]);
    expect(found.links).toEqual([
      { target: "Authorization", relation: "links" },
      { target: "flow.bpmn", relation: "embeds" },
      { target: "Settlement", relation: "depends-on" },
      { target: "Platform", relation: "part-of" },
      { target: "A", relation: "see" },
      { target: "B", relation: "see" },
    ]);
  });

  it("takes the first heading, then the name, as the title", () => {
    expect(extract("page", "a/b.md", "text\n# Real *title*\n").title).toBe("Real *title*");
    expect(extract("page", "a/b.md", "text").title).toBe("b");
  });

  it("reports a front matter that does not parse", () => {
    expect(extract("page", "a.md", "---\na: [\n---\nx").problems[0]).toMatch(/front matter/);
  });
});

describe("diagrams", () => {
  it("reads the links of an Excalidraw drawing and ignores deleted elements", () => {
    const found = extract("excalidraw", "a.excalidraw", JSON.stringify({ elements: [
      { type: "text", text: "Gateway" },
      { type: "rectangle", link: "[[Gateway page]]" },
      { type: "text", text: "[[Old]]", isDeleted: true },
    ] }));
    expect(found.text).toBe("Gateway");
    expect(found.links).toEqual([{ target: "Gateway page", relation: "links" }]);
    expect(extract("excalidraw", "a.excalidraw", "{").problems).toHaveLength(1);
  });

  it("reads a draw.io diagram, plain and compressed", () => {
    const model = '<mxGraphModel><root><UserObject label="&lt;b&gt;Core&lt;/b&gt; bank" link="[[Core]]" id="1"><mxCell/></UserObject></root></mxGraphModel>';
    const packed = deflateRawSync(Buffer.from(encodeURIComponent(model))).toString("base64");
    for (const inner of [model, packed]) {
      const found = extract("drawio", "a.drawio", `<mxfile><diagram name="P1">${inner}</diagram></mxfile>`);
      expect(found.problems).toEqual([]);
      expect(found.text).toBe("P1\nCore bank");
      expect(found.links).toEqual([{ target: "Core", relation: "links" }]);
    }
  });

  it("refuses a compressed page that grows without end", () => {
    const bomb = deflateRawSync(Buffer.alloc(40 * 1024 * 1024, 97)).toString("base64");
    expect(extract("drawio", "a.drawio", `<mxfile><diagram>${bomb}</diagram></mxfile>`).problems).toHaveLength(1);
  });

  it("reads the names and the documentation of a BPMN process", () => {
    const found = extract("bpmn", "a.bpmn", `<?xml version="1.0"?><bpmn:definitions xmlns:bpmn="x"><bpmn:process id="p" name="Pay">
      <bpmn:task id="t" name="Authorize"><bpmn:documentation>See [[Authorization]]</bpmn:documentation></bpmn:task></bpmn:process></bpmn:definitions>`);
    expect(found.title).toBe("Pay");
    expect(found.links).toEqual([{ target: "Authorization", relation: "links" }]);
  });

  it("refuses XML with an entity", () => {
    expect(extract("bpmn", "a.bpmn", '<!DOCTYPE x [<!ENTITY a "b">]><definitions/>').problems[0]).toMatch(/refused/);
  });

  it("reads the links of a story, and not its lists of points", () => {
    const found = extract("lonely-chart", "a.lcl", [
      "lcl: 1.0", "document:", "  id: a", '  title: "The flow"', "# about [[Theme]]", "model:", "  entities:",
      "    - {id: gw, title: Gateway, description: \"Opens [[Gateway page]]\"}", "    points: [[0, 1], [2, 3]]",
    ].join("\n"));
    expect(found.title).toBe("The flow");
    expect(found.links.map((link) => link.target)).toEqual(["Theme", "Gateway page"]);
  });

  it("checks that an image is the image its name says", () => {
    const png = Buffer.from("89504e470d0a1a0a00", "hex").toString("base64");
    expect(extract("image", "a.png", png).problems).toEqual([]);
    expect(extract("image", "a.jpg", png).problems).toHaveLength(1);
  });
});

describe("the resolver", () => {
  const resolver = new Resolver(
    [
      { id: 1, path: "payments/Cycle.md", title: "Payment cycle" },
      { id: 2, path: "payments/flow.bpmn", title: "Flow" },
      { id: 3, path: "trade/Cycle.md", title: "Trade cycle" },
      { id: 4, path: "Liquidação.md", title: "Liquidação" },
    ],
    [{ path: "old/place.md", id: 4 }],
  );
  it("prefers the folder of the source", () => {
    expect(resolver.resolve("Cycle", "trade/x.md")).toBe(3);
    expect(resolver.resolve("flow.bpmn", "payments/x.md")).toBe(2);
  });
  it("does not guess between two documents of one name", () => {
    expect(resolver.resolve("Cycle", "x.md")).toBeNull();
    expect(resolver.resolve("payments/cycle", "x.md")).toBe(1);
  });
  it("ignores case and accents, and follows a former path", () => {
    expect(resolver.resolve("liquidacao", "x.md")).toBe(4);
    expect(resolver.resolve("trade CYCLE", "x.md")).toBe(3);
    expect(resolver.resolve("old/place", "x.md")).toBe(4);
  });
});

it("reads the three forms of a link", () => {
  expect(linksInText("[[a]] ![[b.lcl]] [[c|d]] [[#here]]")).toEqual([
    { target: "a", relation: "links" }, { target: "b.lcl", relation: "embeds" }, { target: "c", relation: "links" },
  ]);
});

describe("the files of a story", () => {
  it("finds them in both spellings, and never one outside the folder", () => {
    expect(filesOfStory(`source: a.mmd\nviews: [{source: "b c.bpmn", image: 'd/e.png'}]`)).toEqual(["a.mmd", "b c.bpmn", "d/e.png"]);
    expect(filesOfStory(`<bpmn id="v" source="a &amp; b.bpmn"/>`)).toEqual(["a & b.bpmn"]);
    expect(filesOfStory("source: ../a.mmd\nsource: /etc/x.png\nsource: a/./b.mmd\nsource: page.md\nsource: none")).toEqual([]);
  });

  it("knows the two extensions of a story, and Mermaid", () => {
    expect([kindOf("a/b.lcl.xml"), kindOf("b.lcl"), kindOf("b.xml"), kindOf("b.mmd")]).toEqual(["lonely-chart", "lonely-chart", null, "mermaid"]);
    expect(extract("mermaid", "a.mmd", "flowchart LR\n %% [[Page]]\n a[[Shape]] --> b\n").links).toEqual([{ target: "Page", relation: "links" }]);
  });
});

describe("a diagram written in the text of a page", () => {
  const drawing = JSON.stringify({ type: "excalidraw", elements: [{ type: "text", text: "Gateway" }, { type: "rectangle", link: "[[Fees]]" }] });

  it("is a block named by its kind, with where it is in the text", () => {
    const page = ["---", "title: Flow", "---", "# Flow", "", "```excalidraw", drawing, "```", "", "After."].join("\n");
    const [block, ...others] = diagramBlocks(page);
    expect(others).toEqual([]);
    expect(block).toEqual({ kind: "excalidraw", content: `${drawing}\n`, start: page.indexOf("```excalidraw"), end: page.indexOf("\n\nAfter."), line: 5 });
    expect(page.slice(block?.start, block?.end)).toBe(`\`\`\`excalidraw\n${drawing}\n\`\`\``);
  });

  it("names every kind of diagram, and no other word", () => {
    expect(BLOCK_KINDS).toEqual(["mermaid", "excalidraw", "drawio", "bpmn", "lonely-chart"]);
    expect(BLOCK_KINDS.map((kind) => blockKind(kind))).toEqual(BLOCK_KINDS);
    expect([blockKind(" Excalidraw the flow "), blockKind("BPMN"), blockKind("lonely-chart\ttitle")]).toEqual(["excalidraw", "bpmn", "lonely-chart"]);
    // `lcl` names the language, so a block named so shows a story as code.
    expect(["lcl", "excalidraws", "draw.io", "page", "image", "", "js excalidraw"].map(blockKind)).toEqual([null, null, null, null, null, null, null]);
  });

  it("is a diagram only at the first column and outside other code", () => {
    const none = [
      " ```bpmn\n<x/>\n```\n", "- item\n\n  ```bpmn\n  <x/>\n  ```\n", "> ```bpmn\n> <x/>\n> ```\n", "    ```bpmn\n    <x/>\n",
      "````md\n```bpmn\n<x/>\n```\n````\n", "~~~\n```bpmn\n<x/>\n```\n", "```bpmn `x`\n<x/>\n```\n", "---\na: |\n  ```bpmn\n---\ntext\n",
    ];
    for (const page of none) expect(diagramBlocks(page), page).toEqual([]);
    expect(diagramBlocks("~~~bpmn\n<x/>\n~~~~\n").map((block) => block.content)).toEqual(["<x/>\n"]);
    expect(diagramBlocks("```bpmn\n<x/>\n ``` \t\n```\n").map((block) => block.content)).toEqual(["<x/>\n"]);
  });

  it("goes to the end of the page when nothing closes it", () => {
    expect(diagramBlocks("a\n```mermaid\ngraph TD\n``\n")).toEqual([{ kind: "mermaid", content: "graph TD\n``\n", start: 2, end: 25, line: 1 }]);
    expect(diagramBlocks("```mermaid")).toEqual([{ kind: "mermaid", content: "", start: 0, end: 10, line: 0 }]);
  });

  it("is written with a fence longer than any fence inside it, and read back whole", () => {
    expect(diagramBlock("mermaid", "graph TD\n  a --> b")).toBe("```mermaid\ngraph TD\n  a --> b\n```");
    expect(diagramBlock("bpmn", "")).toBe("```bpmn\n```");
    expect(diagramBlock("lonely-chart", "text: |\n  ```\n  code\n  ````\n")).toBe("`````lonely-chart\ntext: |\n  ```\n  code\n  ````\n`````");
    // A run of backticks inside a line closes nothing.
    expect(diagramBlock("mermaid", "a[\"x ```` y\"]\n")).toBe("```mermaid\na[\"x ```` y\"]\n```");
    for (const content of ["", "x\n", "```\n", "a\n ````\nb\n", "\t`````\n", "~~~\n", "a\r\n```\r\nb\r\n", "{\"text\": \"```\"}\n"]) {
      for (const kind of BLOCK_KINDS) {
        const page = `Before.\n\n${diagramBlock(kind, content)}\n\nAfter.\n`;
        expect(diagramBlocks(page).map((block) => [block.kind, block.content]), JSON.stringify(content)).toEqual([[kind, content]]);
      }
    }
  });

  it("gives the page the links and the words of its diagrams, and not their JSON or XML", () => {
    const bpmn = '<bpmn:definitions xmlns:bpmn="x"><bpmn:process id="p"><bpmn:task id="t" name="Authorize the card"><bpmn:documentation>See [[Authorization]]</bpmn:documentation></bpmn:task></bpmn:process></bpmn:definitions>';
    const page = ["# Flow", "", "Starts in [[Home]].", "", diagramBlock("excalidraw", drawing), "", diagramBlock("bpmn", bpmn), "", "```json", "[[not a link]]", "```", ""].join("\n");
    const found = extract("page", "flows/Flow.md", page);
    expect(found.problems).toEqual([]);
    expect(found.links).toEqual([{ target: "Home", relation: "links" }, { target: "Fees", relation: "links" }, { target: "Authorization", relation: "links" }]);
    expect(found.text).toBe("# Flow\n\nStarts in [[Home]].\n\nGateway\n\nAuthorize the card\nSee [[Authorization]]\n\n```json\n[[not a link]]\n```\n");
  });

  it("gives the page the files that a story of its text draws, and the links of a Mermaid diagram", () => {
    const story = 'lcl: 1.0\ndocument:\n  title: "The flow"\n# about [[Theme]]\nviews:\n  - {id: v, source: pay.bpmn, title: "The payment"}\n';
    const found = extract("page", "flows/Flow.md", `${diagramBlock("lonely-chart", story)}\n\n${diagramBlock("mermaid", "graph TD\n  %% [[Clearing]]\n  a --> b\n")}\n`);
    expect(found.title).toBe("Flow");
    expect(found.links).toEqual([{ target: "pay.bpmn", relation: "draws" }, { target: "Theme", relation: "links" }, { target: "Clearing", relation: "links" }]);
    // The Mermaid diagram stays in the text as it is written, as before.
    expect(found.text).toBe('"The flow"\nThe payment\n\n```mermaid\ngraph TD\n  %% [[Clearing]]\n  a --> b\n```\n'.replace('"The flow"', "The flow"));
  });

  it("keeps a page a page when a diagram of its text is not one", () => {
    const found = extract("page", "a.md", "Text.\n\n```excalidraw\n{ not json\n```\n\n```drawio\n<mxfile><!DOCTYPE x>\n```\n");
    expect(found.problems).toEqual([]);
    expect(found.text).toBe("Text.\n\n\n\n\n");
  });
});
