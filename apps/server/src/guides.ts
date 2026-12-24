// What an agent needs to write each kind of document. Each example is checked by a test.
import type { Kind } from "@lonely-wiki/core";

export const GUIDES: Readonly<Record<Kind, { how: string; example: string }>> = {
  page: {
    how: "Markdown, with optional YAML front matter. `[[Page]]` links, `[[Page|words]]` links with other words, `![[diagram.lcl]]` embeds a document. A key of the front matter whose value is a quoted link is a typed relation. A block of code named `mermaid` is drawn as a Mermaid diagram, and one that names its language is colored. `$a^2$` is a formula, `[^1]` with `[^1]: text` is a note at the foot, `- [ ]` and `- [x]` are tasks. Raw HTML is shown as text. `review: 2027-03-01` in the front matter is the day by which someone reads the page again: the upkeep lists the pages whose day passed.",
    example: '---\ntitle: Authorization\ntags: [payments]\npart-of: "[[Payment cycle]]"\n---\nThe issuer answers in two seconds. Then comes [[Settlement|the settlement]].\n\n![[payment-cycle.bpmn]]\n',
  },
  "lonely-chart": {
    how: "A story of lonely-chart, in LCL: a model of entities and relations, views that draw them, and stories whose scenes reveal them step by step. Leave out `at` and the compiler places the boxes. Put `[[Page]]` inside the quoted `description` of an entity to link it. Every id is in lower case with hyphens. The compiler checks the story: call `check` and correct what it reports before you propose. A view can also draw another document of the wiki: `kind: bpmn`, `excalidraw`, `drawio` or `mermaid` with `source: authorization.bpmn`, a path from the folder of the story that stays inside it. Each appearance then binds an entity or a relation to a part of the drawing by its id, such as `{entity: hold, part: Task_hold}`; in Mermaid it is `{entity: web, node: web}` and `{relation: asks, edge: \"web>store\"}`.",
    example: `lcl: 1.0
document:
  id: payment
  title: How a payment is authorized
  language: en

model:
  entities:
    - {id: shop, title: Shop}
    - {id: acquirer, title: Acquirer}
    - {id: issuer, title: Issuer, description: "Decides, see [[Authorization]]"}
  relations:
    - {id: asks, from: shop, to: acquirer, label: asks}
    - {id: forwards, from: acquirer, to: issuer, label: forwards}

views:
  - id: path
    kind: canvas
    appearances:
      - {entity: shop, shape: rectangle}
      - {entity: acquirer, shape: rectangle}
      - {entity: issuer, shape: rectangle}
      - {relation: asks}
      - {relation: forwards}

stories:
  - id: main
    scenes:
      - id: the-request
        view: path
        actions:
          - reveal: [shop, acquirer]
          - reveal: [asks]
          - reveal: [issuer, forwards]
`,
  },
  excalidraw: {
    how: "The JSON of an Excalidraw file: `type`, `version` and the list `elements`. The `link` of an element may be `[[Page]]`.",
    example: JSON.stringify({
      type: "excalidraw", version: 2, source: "lonely-wiki",
      elements: [
        { id: "box", type: "rectangle", x: 0, y: 0, width: 200, height: 80, link: "[[Authorization]]" },
        { id: "label", type: "text", x: 40, y: 28, width: 120, height: 25, text: "Authorize", fontSize: 20, fontFamily: 5 },
      ],
      appState: {}, files: {},
    }, null, 2),
  },
  mermaid: {
    how: "A diagram of Mermaid 13 of any kind: flowchart, sequence, class, state, entity relationship, gantt, pie, mind map, timeline and the others. The first line names the kind. `[[ ]]` is a shape there, so a link to a page goes in a comment: `%% [[Page]]`. A small diagram that belongs to one page can also be written in the page, in a block of code named `mermaid`. A story of lonely-chart tells a flowchart or a sequence diagram part by part.",
    example: "flowchart LR\n  %% [[Authorization]]\n  shop[Shop] -->|asks| acquirer[Acquirer]\n  acquirer --> issuer{Approved?}\n",
  },
  drawio: {
    how: "The XML of draw.io, not compressed. Wrap a cell in `UserObject` with `link=\"[[Page]]\"` to link it.",
    example: `<mxfile>
  <diagram name="Page 1">
    <mxGraphModel>
      <root>
        <mxCell id="0"/>
        <mxCell id="1" parent="0"/>
        <UserObject id="2" label="Acquirer" link="[[Authorization]]">
          <mxCell style="rounded=0;whiteSpace=wrap;html=1;" vertex="1" parent="1">
            <mxGeometry x="40" y="40" width="140" height="60" as="geometry"/>
          </mxCell>
        </UserObject>
      </root>
    </mxGraphModel>
  </diagram>
</mxfile>
`,
  },
  bpmn: {
    how: "BPMN 2.0 XML with its diagram interchange (`bpmndi`), because a process without shapes draws nothing. Put `[[Page]]` in the `documentation` of an element to link it.",
    example: `<?xml version="1.0" encoding="UTF-8"?>
<bpmn:definitions xmlns:bpmn="http://www.omg.org/spec/BPMN/20100524/MODEL" xmlns:bpmndi="http://www.omg.org/spec/BPMN/20100524/DI" xmlns:dc="http://www.omg.org/spec/DD/20100524/DC" xmlns:di="http://www.omg.org/spec/DD/20100524/DI" id="definitions" targetNamespace="http://lonely-wiki">
  <bpmn:process id="process" name="Authorization" isExecutable="false">
    <bpmn:startEvent id="start" name="Card read"><bpmn:outgoing>flow</bpmn:outgoing></bpmn:startEvent>
    <bpmn:task id="task" name="Authorize">
      <bpmn:documentation>See [[Authorization]]</bpmn:documentation>
      <bpmn:incoming>flow</bpmn:incoming>
    </bpmn:task>
    <bpmn:sequenceFlow id="flow" sourceRef="start" targetRef="task"/>
  </bpmn:process>
  <bpmndi:BPMNDiagram id="diagram">
    <bpmndi:BPMNPlane id="plane" bpmnElement="process">
      <bpmndi:BPMNShape id="start_di" bpmnElement="start"><dc:Bounds x="160" y="102" width="36" height="36"/></bpmndi:BPMNShape>
      <bpmndi:BPMNShape id="task_di" bpmnElement="task"><dc:Bounds x="250" y="80" width="100" height="80"/></bpmndi:BPMNShape>
      <bpmndi:BPMNEdge id="flow_di" bpmnElement="flow"><di:waypoint x="196" y="120"/><di:waypoint x="250" y="120"/></bpmndi:BPMNEdge>
    </bpmndi:BPMNPlane>
  </bpmndi:BPMNDiagram>
</bpmn:definitions>
`,
  },
  image: {
    how: "The bytes of a PNG, JPEG, GIF or WebP picture, as base64 in `content`, with the extension of its format in the path. The wiki reads the first bytes and refuses a file that is not what its extension says. At most 6 MiB of bytes. A page shows it with `![[pictures/name.png]]`. Describe in the page what the picture shows: a reader who cannot see it reads that.",
    // One transparent pixel.
    example: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
  },
  file: {
    how: "The bytes of a file that the wiki keeps as it is and offers as a download: PDF, Word, Excel, PowerPoint, OpenDocument, CSV, plain text or ZIP, as base64 in `content`, with its extension in the path. The wiki reads the first bytes and refuses a file that is not what its extension says. At most 6 MiB of bytes. A page shows a card for it with `![[files/name.csv]]`. What the reader must know goes in the page: the wiki does not search inside a file.",
    // "day,sales\n2026-01-05,12\n"
    example: "ZGF5LHNhbGVzCjIwMjYtMDEtMDUsMTIK",
  },
};
