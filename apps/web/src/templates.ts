// What a new document of each kind starts with: the smallest one that its editor opens.
import { kindOf, nameOf } from "@lonely-wiki/core/kinds";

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
