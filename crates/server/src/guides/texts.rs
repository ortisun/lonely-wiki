//! The texts of the guides: what an agent is told about each kind of document, and a document
//! of that kind that the wiki takes. Edit them here. Each text is one string on one line, so
//! that a change shows as the line it changes, and `rustfmt` leaves the lines as they are.
//!
//! `tests/guides.rs` checks every example with the rules of `crates/core`, and `tests/wiki.rs`
//! sends them through `check`. `tests/node/mcp.json` holds the guide of a page as the tool
//! `writing_guide` answers it: a change of that guide is written there too.

use lonely_wiki_core::Kind;

use super::Guide;

/// The kinds in the order in which the guides are listed.
#[rustfmt::skip]
pub(super) const ORDER: [Kind; 8] = [Kind::Page, Kind::LonelyChart, Kind::Excalidraw, Kind::Mermaid, Kind::Drawio, Kind::Bpmn, Kind::Image, Kind::File];

/// The guide of a kind.
#[rustfmt::skip]
pub(super) const fn of(kind: Kind) -> Guide {
    match kind {
        Kind::Page => Guide {
            how: "Markdown, with optional YAML front matter. `[[Page]]` links, `[[Page|words]]` links with other words, `![[diagram.lcl]]` embeds a document. A key of the front matter whose value is a quoted link is a typed relation. A small diagram that belongs to one page is written in the text of that page, in a block of code named by its kind: `mermaid`, `excalidraw`, `drawio`, `bpmn` or `lonely-chart`. The fence starts at the first column of a line, outside a list or a quotation, and the block holds the diagram in the format that `writing_guide` gives for that kind, not encoded. A `[[link]]` inside it is a link of the page. `check` answers a warning, with the kind and the line, for a block that cannot be drawn. A diagram that several pages show, or that a story tells, is a document. A block of code that names a language is colored. `$a^2$` is a formula, `[^1]` with `[^1]: text` is a note at the foot, `- [ ]` and `- [x]` are tasks. Raw HTML is shown as text. `review: 2027-03-01` in the front matter is the day by which someone reads the page again: the upkeep lists the pages whose day passed.",
            example: "---\ntitle: Authorization\ntags: [payments]\npart-of: \"[[Payment cycle]]\"\n---\nThe issuer answers in two seconds. Then comes [[Settlement|the settlement]].\n\n![[payment-cycle.bpmn]]\n\n```mermaid\nsequenceDiagram\n  Shop->>Issuer: authorization request\n  Issuer-->>Shop: approved\n  %% [[Clearing]]\n```\n",
        },
        Kind::LonelyChart => Guide {
            how: "A story of lonely-chart, in LCL: a model of entities and relations, views that draw them, and stories whose scenes reveal them step by step. Leave out `at` and the compiler places the boxes. Put `[[Page]]` inside the quoted `description` of an entity to link it. Every id is in lower case with hyphens. The compiler checks the story: call `check` and correct what it reports before you propose. A view can also draw another document of the wiki: `kind: bpmn`, `excalidraw`, `drawio` or `mermaid` with `source: authorization.bpmn`, a path from the folder of the story that stays inside it. Each appearance then binds an entity or a relation to a part of the drawing by its id, such as `{entity: hold, part: Task_hold}`; in Mermaid it is `{entity: web, node: web}` and `{relation: asks, edge: \"web>store\"}`.",
            example: "lcl: 1.0\ndocument:\n  id: payment\n  title: How a payment is authorized\n  language: en\n\nmodel:\n  entities:\n    - {id: shop, title: Shop}\n    - {id: acquirer, title: Acquirer}\n    - {id: issuer, title: Issuer, description: \"Decides, see [[Authorization]]\"}\n  relations:\n    - {id: asks, from: shop, to: acquirer, label: asks}\n    - {id: forwards, from: acquirer, to: issuer, label: forwards}\n\nviews:\n  - id: path\n    kind: canvas\n    appearances:\n      - {entity: shop, shape: rectangle}\n      - {entity: acquirer, shape: rectangle}\n      - {entity: issuer, shape: rectangle}\n      - {relation: asks}\n      - {relation: forwards}\n\nstories:\n  - id: main\n    scenes:\n      - id: the-request\n        view: path\n        actions:\n          - reveal: [shop, acquirer]\n          - reveal: [asks]\n          - reveal: [issuer, forwards]\n",
        },
        Kind::Excalidraw => Guide {
            how: "The JSON of an Excalidraw file: `type`, `version` and the list `elements`. The `link` of an element may be `[[Page]]`.",
            example: "{\n  \"type\": \"excalidraw\",\n  \"version\": 2,\n  \"source\": \"lonely-wiki\",\n  \"elements\": [\n    {\n      \"id\": \"box\",\n      \"type\": \"rectangle\",\n      \"x\": 0,\n      \"y\": 0,\n      \"width\": 200,\n      \"height\": 80,\n      \"link\": \"[[Authorization]]\"\n    },\n    {\n      \"id\": \"label\",\n      \"type\": \"text\",\n      \"x\": 40,\n      \"y\": 28,\n      \"width\": 120,\n      \"height\": 25,\n      \"text\": \"Authorize\",\n      \"fontSize\": 20,\n      \"fontFamily\": 5\n    }\n  ],\n  \"appState\": {},\n  \"files\": {}\n}",
        },
        Kind::Mermaid => Guide {
            how: "A diagram of Mermaid 13 of any kind: flowchart, sequence, class, state, entity relationship, gantt, pie, mind map, timeline and the others. The first line names the kind. `[[ ]]` is a shape there, so a link to a page goes in a comment: `%% [[Page]]`. A small diagram that belongs to one page can also be written in the page, in a block of code named `mermaid`. A story of lonely-chart tells a flowchart or a sequence diagram part by part.",
            example: "flowchart LR\n  %% [[Authorization]]\n  shop[Shop] -->|asks| acquirer[Acquirer]\n  acquirer --> issuer{Approved?}\n",
        },
        Kind::Drawio => Guide {
            how: "The XML of draw.io, not compressed. Wrap a cell in `UserObject` with `link=\"[[Page]]\"` to link it.",
            example: "<mxfile>\n  <diagram name=\"Page 1\">\n    <mxGraphModel>\n      <root>\n        <mxCell id=\"0\"/>\n        <mxCell id=\"1\" parent=\"0\"/>\n        <UserObject id=\"2\" label=\"Acquirer\" link=\"[[Authorization]]\">\n          <mxCell style=\"rounded=0;whiteSpace=wrap;html=1;\" vertex=\"1\" parent=\"1\">\n            <mxGeometry x=\"40\" y=\"40\" width=\"140\" height=\"60\" as=\"geometry\"/>\n          </mxCell>\n        </UserObject>\n      </root>\n    </mxGraphModel>\n  </diagram>\n</mxfile>\n",
        },
        Kind::Bpmn => Guide {
            how: "BPMN 2.0 XML with its diagram interchange (`bpmndi`), because a process without shapes draws nothing. Put `[[Page]]` in the `documentation` of an element to link it.",
            example: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<bpmn:definitions xmlns:bpmn=\"http://www.omg.org/spec/BPMN/20100524/MODEL\" xmlns:bpmndi=\"http://www.omg.org/spec/BPMN/20100524/DI\" xmlns:dc=\"http://www.omg.org/spec/DD/20100524/DC\" xmlns:di=\"http://www.omg.org/spec/DD/20100524/DI\" id=\"definitions\" targetNamespace=\"http://lonely-wiki\">\n  <bpmn:process id=\"process\" name=\"Authorization\" isExecutable=\"false\">\n    <bpmn:startEvent id=\"start\" name=\"Card read\"><bpmn:outgoing>flow</bpmn:outgoing></bpmn:startEvent>\n    <bpmn:task id=\"task\" name=\"Authorize\">\n      <bpmn:documentation>See [[Authorization]]</bpmn:documentation>\n      <bpmn:incoming>flow</bpmn:incoming>\n    </bpmn:task>\n    <bpmn:sequenceFlow id=\"flow\" sourceRef=\"start\" targetRef=\"task\"/>\n  </bpmn:process>\n  <bpmndi:BPMNDiagram id=\"diagram\">\n    <bpmndi:BPMNPlane id=\"plane\" bpmnElement=\"process\">\n      <bpmndi:BPMNShape id=\"start_di\" bpmnElement=\"start\"><dc:Bounds x=\"160\" y=\"102\" width=\"36\" height=\"36\"/></bpmndi:BPMNShape>\n      <bpmndi:BPMNShape id=\"task_di\" bpmnElement=\"task\"><dc:Bounds x=\"250\" y=\"80\" width=\"100\" height=\"80\"/></bpmndi:BPMNShape>\n      <bpmndi:BPMNEdge id=\"flow_di\" bpmnElement=\"flow\"><di:waypoint x=\"196\" y=\"120\"/><di:waypoint x=\"250\" y=\"120\"/></bpmndi:BPMNEdge>\n    </bpmndi:BPMNPlane>\n  </bpmndi:BPMNDiagram>\n</bpmn:definitions>\n",
        },
        Kind::Image => Guide {
            how: "The bytes of a PNG, JPEG, GIF or WebP picture, as base64 in `content`, with the extension of its format in the path. The wiki reads the first bytes and refuses a file that is not what its extension says. At most 6 MiB of bytes. A page shows it with `![[pictures/name.png]]`. Describe in the page what the picture shows: a reader who cannot see it reads that.",
            example: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
        },
        Kind::File => Guide {
            how: "The bytes of a file that the wiki keeps as it is and offers as a download: PDF, Word, Excel, PowerPoint, OpenDocument, CSV, plain text or ZIP, as base64 in `content`, with its extension in the path. The wiki reads the first bytes and refuses a file that is not what its extension says. At most 6 MiB of bytes. A page shows a card for it with `![[files/name.csv]]`. What the reader must know goes in the page: the wiki does not search inside a file.",
            example: "ZGF5LHNhbGVzCjIwMjYtMDEtMDUsMTIK",
        },
    }
}
