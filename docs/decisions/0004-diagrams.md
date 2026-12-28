# 4. Each diagram keeps its own format and its own editor

Accepted on 2026-12-15.

| Kind | Drawn and edited by | License |
|---|---|---|
| `.lcl` | lonely-chart, as a separate program | MIT |
| `.excalidraw` | `@excalidraw/excalidraw` | MIT |
| `.bpmn` | `bpmn-js` | Like MIT, with one condition |
| `.drawio` | draw.io, unmodified, as an optional service in a container | Apache 2.0 |
| `.mmd` | Mermaid, drawn in the browser and edited as text ([decision 6](0006-mermaid-draws-its-own-diagrams.md)) | MIT |

**Why.** A file leaves the wiki as it entered and opens in the original tool. The wiki adds only `[[links]]`, in places where each format already allows free text.

**The condition of bpmn-js.** Its license forbids removing or covering the bpmn.io mark on a drawn diagram. The wiki leaves room for it and gives it a light ground in the dark theme. Whoever changes `bpmn-view.tsx` keeps both.

**Fonts of the wiki.** IBM Plex Sans and IBM Plex Mono, under the SIL Open Font License 1.1, come from the packages of Fontsource and are served by the wiki ([how the wiki looks](../design.md)).

**Fonts of Excalidraw.** It names a public server as the second source of each font. The build replaces that address, and stops if a new version writes it in another way.
