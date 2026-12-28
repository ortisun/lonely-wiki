import { describe, expect, it } from "vitest";

import type { Graph } from "../src/api.ts";
import { arrange, around, fit, labels, merged, project, zoomAt } from "../src/graph-layout.ts";

const nodes = Array.from({ length: 24 }, (_, id) => ({ id, title: "Document " + id, path: id + ".md", kind: "page" as const }));
const graph: Graph = { nodes, edges: [
  { from: 0, to: 1, relation: "links" },
  { from: 1, to: 0, relation: "depends-on" },
  { from: 1, to: 2, relation: "embeds" },
  { from: 2, to: 3, relation: "draws" },
] };

describe("exploring connections", () => {
  it("uses the named relation and preserves both directions", () => {
    expect(merged(graph).edges[0]).toEqual({ from: 1, to: 0, relation: "depends-on", both: true });
  });

  it("takes the requested number of steps in either direction", () => {
    expect(around(graph, "2.md", 1).nodes.map((node) => node.id)).toEqual([1, 2, 3]);
    expect(around(graph, "2.md", 2).nodes.map((node) => node.id)).toEqual([0, 1, 2, 3]);
    expect(around(graph, "missing", 1)).toBe(graph);
  });

  it("keeps the point under the cursor through zooming and limits the scale", () => {
    const view = zoomAt(fit, 2, 30, 60);
    expect(view).toEqual({ x: -30, y: -60, zoom: 2 });
    expect(zoomAt(view, 0.5, 30, 60)).toEqual(fit);
    expect(zoomAt(view, 100, 0, 0).zoom).toBe(12);
    expect(zoomAt(view, 0, 0, 0).zoom).toBe(0.5);
  });

  it.each([{width: 360, height: 500}, {width: 1200, height: 700}])("fits linked and isolated documents at $width pixels without label collisions", (size) => {
    const layout = arrange(merged(graph), "2.md");
    expect(layout).toEqual(arrange(merged(graph), "2.md"));
    const points = project(layout, size, fit);
    for (const {x, y} of points) {
      expect(x >= 0 && x <= size.width && y >= 0 && y <= size.height).toBe(true);
    }
    const names = labels(points, size, (title) => title.length * 7, "2.md");
    expect(names.has(2)).toBe(true);
    for (const [id, label] of names) {
      expect(label.x >= label.w / 2 && label.x + label.w / 2 <= size.width).toBe(true);
      expect(label.y >= label.h / 2 && label.y + label.h / 2 <= size.height).toBe(true);
      for (const [other, box] of names) {
        if (id !== other) expect(Math.abs(box.x - label.x) * 2 >= box.w + label.w || Math.abs(box.y - label.y) * 2 >= box.h + label.h).toBe(true);
      }
      for (const {x, y, r} of points) {
        expect(Math.abs(x - label.x) >= r + label.w / 2 || Math.abs(y - label.y) >= r + label.h / 2).toBe(true);
      }
    }
  });

  it("fits an isolated document and clips long names without cutting a surrogate pair", () => {
    const one = { nodes: [{ ...nodes[0]!, title: "🌟".repeat(30) }], edges: [] };
    const size = { width: 320, height: 480 };
    const points = project(arrange(one, null), size, fit);
    const text = labels(points, size, (title) => title.length * 7, null).get(0)?.title;
    expect(text).toMatch(/^(🌟)+…$/u);
  });
});
