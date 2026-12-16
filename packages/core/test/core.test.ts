import { deflateRawSync } from "node:zlib";
import { describe, expect, it } from "vitest";

import { Resolver, checkPath, extract, filesOfStory, kindOf, linksInText } from "../src/index.ts";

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
