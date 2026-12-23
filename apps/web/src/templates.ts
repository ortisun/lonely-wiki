// What a new document starts with: the smallest one that the editor of its kind opens, or a
// template of the wiki. A template is a document kept in the folder `templates/` at the top of
// the wiki: an ordinary document, with versions, that anyone who may write improves.
import { type Kind, extensionOf, isBytes, kindOf, nameOf } from "@lonely-wiki/core/kinds";

const FOLDER = "templates/";

export const isTemplate = (path: string): boolean => path.toLowerCase().startsWith(FOLDER);

/** The templates of one kind, in the order of the list. An image or a file is chosen from the machine, so it has none. */
export function templatesOf<T extends { path: string; kind: Kind }>(documents: readonly T[], kind: Kind): T[] {
  return isBytes(kind) ? [] : documents.filter((one) => one.kind === kind && isTemplate(one.path));
}

/** How a template is called where it is chosen: its file, with its folder inside `templates/`. */
export const templateName = (path: string): string => path.slice(FOLDER.length, path.length - extensionOf(path).length);

/** A day as a page writes it, `2026-12-23`, where the person is. */
export function dayOf(date: Date): string {
  const two = (value: number) => String(value).padStart(2, "0");
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
}

/** A value as the format of the document writes it, so that a name with `&` or `"` leaves a diagram whole. */
function written(path: string, value: string): string {
  const kind = kindOf(path);
  if (kind === "drawio" || kind === "bpmn" || extensionOf(path) === ".lcl.xml") return xml(value);
  // A story names things between double quotes, and a sketch is JSON.
  if (kind === "excalidraw" || kind === "lonely-chart") return JSON.stringify(value).slice(1, -1);
  // Mermaid takes braces only inside a quoted label, where a quote is written by its name.
  if (kind === "mermaid") return value.replaceAll('"', "#quot;");
  return value;
}

/**
 * The content of a template for the new document at `path`: `{{title}}` becomes its name,
 * `{{date}}` today and `{{author}}` whoever creates it. Nothing else is replaced.
 */
export function fill(template: string, path: string, who: { author: string; today?: Date }): string {
  const values: Readonly<Record<string, string>> = { title: nameOf(path), date: dayOf(who.today ?? new Date()), author: who.author };
  return template.replace(/\{\{(title|date|author)\}\}/g, (_, name: string) => written(path, values[name] ?? ""));
}

const id = (name: string): string =>
  name.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^[^a-z]+|-$/g, "") || "story";
const xml = (text: string): string => text.replace(/[&<>"]/g, (char) => `&#${char.charCodeAt(0)};`);

export function blank(path: string): string {
  const name = nameOf(path);
  switch (kindOf(path)) {
    case "page": return `# ${name}\n\n`;
    case "lonely-chart": return `lcl: 1.0
document:
  id: ${id(name)}
  title: ${JSON.stringify(name)}
  language: en

model:
  entities:
    - {id: first, title: First}
    - {id: second, title: Second}
  relations:
    - {id: leads, from: first, to: second, label: leads to}

views:
  - id: overview
    kind: canvas
    appearances:
      - {entity: first, shape: rectangle}
      - {entity: second, shape: rectangle}
      - {relation: leads}

stories:
  - id: main
    scenes:
      - id: beginning
        view: overview
        actions:
          - reveal: [first]
          - reveal: [second, leads]
`;
    case "mermaid": return "flowchart LR\n  first[First] -->|leads to| second[Second]\n";
    case "excalidraw": return `${JSON.stringify({ type: "excalidraw", version: 2, source: "lonely-wiki", elements: [], appState: {}, files: {} }, null, 2)}\n`;
    case "drawio": return `<mxfile>\n  <diagram name="${xml(name)}">\n    <mxGraphModel>\n      <root>\n        <mxCell id="0"/>\n        <mxCell id="1" parent="0"/>\n      </root>\n    </mxGraphModel>\n  </diagram>\n</mxfile>\n`;
    case "bpmn": return `<?xml version="1.0" encoding="UTF-8"?>
<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC" id="definitions" targetNamespace="http://lonely-wiki">
  <bpmn:process id="process" name="${xml(name)}" isExecutable="false">
    <bpmn:startEvent id="start"/>
  </bpmn:process>
  <bpmndi:BPMNDiagram id="diagram">
    <bpmndi:BPMNPlane id="plane" bpmnElement="process">
      <bpmndi:BPMNShape id="start_di" bpmnElement="start"><dc:Bounds x="160" y="102" width="36" height="36"/></bpmndi:BPMNShape>
    </bpmndi:BPMNPlane>
  </bpmndi:BPMNDiagram>
</bpmn:definitions>
`;
    default: return "";
  }
}
