// What a new document starts with: the blank one of its kind, or a template of the wiki with
// its three names replaced.
import { describe, expect, it } from "vitest";

import { dayOf, fill, isTemplate, templateName, templatesOf } from "../src/templates.ts";

const entry = (path: string, kind: string) => ({ path, kind } as { path: string; kind: "page" });

describe("the templates of the wiki", () => {
  const documents = [
    entry("Home.md", "page"), entry("templates/Decision.md", "page"), entry("Templates/meetings/Weekly.md", "page"),
    entry("templates/Flow.mmd", "mermaid"), entry("templates/Process.bpmn", "bpmn"), entry("templates/seal.png", "image"), entry("templates/Rules.pdf", "file"),
    entry("notes/templates/Old.md", "page"), entry("templates.md", "page"),
  ];

  it("are the documents in the folder templates/ at the top, of the kind asked for", () => {
    expect(templatesOf(documents, "page").map((one) => one.path)).toEqual(["templates/Decision.md", "Templates/meetings/Weekly.md"]);
    expect(templatesOf(documents, "mermaid").map((one) => one.path)).toEqual(["templates/Flow.mmd"]);
    expect(templatesOf(documents, "bpmn").map((one) => one.path)).toEqual(["templates/Process.bpmn"]);
    expect(templatesOf(documents, "excalidraw")).toEqual([]);
  });

  it("are never an image or a file, which start from the machine of the person", () => {
    expect(templatesOf(documents, "image")).toEqual([]);
    expect(templatesOf(documents, "file")).toEqual([]);
  });

  it("are called by their file, with the folder inside templates/", () => {
    expect(templateName("templates/Decision.md")).toBe("Decision");
    expect(templateName("Templates/meetings/Weekly.md")).toBe("meetings/Weekly");
    expect(isTemplate("notes/templates/Old.md")).toBe(false);
    expect(isTemplate("TEMPLATES/x.md")).toBe(true);
  });
});

describe("a new document from a template", () => {
  const who = { author: "Ana Lima", today: new Date(2026, 11, 23, 23, 30) };

  it("gets its name, today and who creates it", () => {
    expect(fill("# {{title}}\n\nBy {{author}} on {{date}}. {{title}} again.", "decisions/Two retries.md", who))
      .toBe("# Two retries\n\nBy Ana Lima on 2026-12-23. Two retries again.");
  });

  it("writes the day of the person, not the day in Greenwich", () => {
    expect(dayOf(new Date(2026, 0, 5, 0, 10))).toBe("2026-01-05");
    expect(dayOf(new Date(2026, 11, 31, 23, 59))).toBe("2026-12-31");
  });

  it("replaces nothing else", () => {
    const text = "{{ title }} {{Title}} {{time}} {title} {{{title}}} $title {{author.name}}";
    expect(fill(text, "a.md", who)).toBe("{{ title }} {{Title}} {{time}} {title} {a} $title {{author.name}}");
  });

  it("does not read what it wrote again", () => {
    expect(fill("{{title}} by {{author}}", "{{author}}.md", { ...who, author: "{{date}}" })).toBe("{{author}} by {{date}}");
  });

  it("keeps a diagram a diagram, whatever the name holds", () => {
    const odd = { ...who, author: 'Ana "the owner" <ana>' };
    expect(fill('<mxfile><diagram name="{{title}}">{{author}}</diagram></mxfile>', "R&D.drawio", odd))
      .toBe('<mxfile><diagram name="R&#38;D">Ana &#34;the owner&#34; &#60;ana&#62;</diagram></mxfile>');
    expect(fill('<bpmn:process name="{{title}}"/>', "R&D.bpmn", odd)).toBe('<bpmn:process name="R&#38;D"/>');
    expect(JSON.parse(fill('{"text": "{{title}} by {{author}}"}', "R&D.excalidraw", odd))).toEqual({ text: 'R&D by Ana "the owner" <ana>' });
    expect(fill('title: "{{title}} by {{author}}"', "R&D.lcl", odd)).toBe('title: "R&D by Ana \\"the owner\\" <ana>"');
    expect(fill("<document title=\"{{title}}\"/>", "R&D.lcl.xml", odd)).toBe('<document title="R&#38;D"/>');
    expect(fill('flowchart LR\n  a["{{title}} by {{author}}"]', "R&D.mmd", odd)).toBe('flowchart LR\n  a["R&D by Ana #quot;the owner#quot; <ana>"]');
    expect(fill("{{title}} by {{author}}", "R&D.md", odd)).toBe('R&D by Ana "the owner" <ana>');
  });
});
