import { forceCenter, forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY } from "d3-force";
import type { SimulationNodeDatum } from "d3-force";

import type { Graph } from "./api.ts";

interface Node extends SimulationNodeDatum {
  id: number; path: string; title: string; kind: Graph["nodes"][number]["kind"]; degree: number; x: number; y: number;
}

/** One line between two documents, whichever way the links go. */
interface Line { from: number; to: number; relation: string; both: boolean }

/** Where each document goes. The same graph always gives the same picture. */
export function arrange({ nodes, edges }: ReturnType<typeof merged>, center: string | null): Node[] {
  const degree = new Map<number, number>();
  for (const { from, to } of edges) for (const id of [from, to]) degree.set(id, (degree.get(id) ?? 0) + 1);
  const placed = nodes.map((node, index): Node => {
    const angle = index * 2.399963;
    const distance = 18 * Math.sqrt(index + 1);
    return { ...node, degree: degree.get(node.id) ?? 0, x: distance * Math.cos(angle), y: distance * Math.sin(angle) };
  });
  const linked = placed.filter((node) => node.degree > 0);
  const focus = linked.find((node) => node.path === center);
  if (focus) focus.fx = focus.fy = 0;
  const simulation = forceSimulation(linked)
    .force("link", forceLink<Node, { source: number; target: number }>(edges.map(({ from, to }) => ({ source: from, target: to }))).id((node) => node.id).distance(170).strength(0.35))
    .force("charge", forceManyBody().strength(-900).distanceMax(900)).force("collide", forceCollide(58))
    .force("center", forceCenter(0, 0)).force("x", forceX(0).strength(0.05)).force("y", forceY(0).strength(0.07)).stop();
  simulation.tick(Math.min(300, Math.ceil(30_000 / Math.max(linked.length, 1)) + 60));
  return placed.sort((a, b) => b.degree - a.degree);
}

/** One line from a document to another: the relation that someone named wins over a plain link. */
export function merged(graph: Graph): { nodes: Graph["nodes"]; edges: Line[] } {
  const pairs = new Map<string, Graph["edges"]>();
  for (const edge of graph.edges) {
    const key = [edge.from, edge.to].sort((a, b) => a - b).join();
    pairs.set(key, [...(pairs.get(key) ?? []), edge]);
  }
  const edges = [...pairs.values()].map((same): Line => {
    const best = same.reduce((known, edge) => (rank(edge.relation) > rank(known.relation) ? edge : known));
    return { from: best.from, to: best.to, relation: best.relation, both: same.some((edge) => edge.from === best.to) };
  });
  return { nodes: graph.nodes, edges };
}

/** The graph within some steps of one document, or the whole one. */
export function around(graph: Graph, path: string | null, steps: number): Graph {
  const center = graph.nodes.find((node) => node.path === path);
  if (!center) return graph;
  let reached = new Set([center.id]);
  for (let step = 0; step < steps; step++) {
    const next = new Set(reached);
    for (const { from, to } of graph.edges) {
      if (reached.has(from)) next.add(to);
      if (reached.has(to)) next.add(from);
    }
    reached = next;
  }
  return { nodes: graph.nodes.filter(({ id }) => reached.has(id)), edges: graph.edges.filter(({ from, to }) => reached.has(from) && reached.has(to)) };
}

/** A typed relation says more than an embed, and an embed more than a link. */
export const rank = (relation: string) => (relation === "links" ? 0 : relation === "embeds" || relation === "draws" ? 1 : 2);

export interface View { x: number; y: number; zoom: number }
export const fit: View = { x: 0, y: 0, zoom: 1 };
export interface Size { width: number; height: number }

/** Keep the world point under the pointer still while the scale changes. */
export function zoomAt(view: View, factor: number, x: number, y: number): View {
  const zoom = Math.min(12, Math.max(0.5, view.zoom * factor));
  return { x: x + (view.x - x) * zoom / view.zoom, y: y + (view.y - y) * zoom / view.zoom, zoom };
}

/** Project into the actual viewport. Leave a separate row for documents with no connections.
 * Keep text in screen pixels, even when a large graph has to fit a narrow screen. */
export function project(nodes: Node[], { width, height }: Size, view: View) {
  const linked = nodes.filter((node) => node.degree);
  const alone = nodes.length - linked.length;
  const columns = Math.min(alone, Math.max(1, Math.round(Math.sqrt(alone * width / (2 * height)))));
  const rows = alone ? Math.ceil(alone / columns) : 0;
  const reserved = linked.length ? Math.min(height * rows / (rows + Math.sqrt(linked.length)), 90 * rows) : height;
  const room = height - reserved;
  const xs = linked.map((node) => node.x);
  const ys = linked.map((node) => node.y);
  const west = Math.min(...xs), east = Math.max(...xs), north = Math.min(...ys), south = Math.max(...ys);
  const scaleX = Math.max(1, width - Math.min(230, width * 0.25)) / Math.max(440, east - west);
  const scaleY = Math.max(1, room - Math.min(136, room * 0.35)) / Math.max(320, south - north);
  const size = Math.min(1.15, Math.sqrt(width * height / (Math.max(1, nodes.length) * 15000)));
  return nodes.map((node, index) => {
    const i = index - linked.length;
    const inRow = i < 0 ? 0 : Math.min(columns, alone - Math.floor(i / columns) * columns);
    const x = node.degree ? (node.x - (west + east) / 2) * scaleX : ((i % columns + 0.5) / inRow - 0.5) * width;
    const y = node.degree ? (node.y - (north + south) / 2) * scaleY - reserved / 2
      : room + (Math.floor(i / columns) + 0.5) * reserved / rows - height / 2 - Math.min(12, reserved / rows / 6);
    const r = Math.max(3, (8 + Math.min(9, Math.sqrt(node.degree) * 3)) * Math.min(1.2, size * Math.sqrt(view.zoom)));
    return { ...node, x: width / 2 + x * view.zoom + view.x, y: height / 2 + y * view.zoom + view.y, r };
  });
}

export type Point = ReturnType<typeof project>[number];
interface Rect { x: number; y: number; w: number; h: number }
const overlaps = (a: Rect, b: Rect) => Math.abs(a.x - b.x) * 2 < a.w + b.w + 4 && Math.abs(a.y - b.y) * 2 < a.h + b.h + 4;

/** Give hubs first choice. Try both sides and both vertical positions before hiding a label.
 * A fixed budget keeps the number of collision checks bounded even on large wikis. */
export function labels(points: Point[], { width, height }: Size, measure: (title: string) => number, center: string | null) {
  const visible = points.filter(({ x, y }) => x >= 0 && x <= width && y >= 0 && y <= height);
  const taken: Rect[] = visible.map(({ x, y, r }) => ({ x, y, w: 2 * r + 6, h: 2 * r + 6 }));
  const result = new Map<number, Rect & { title: string }>();
  // In a dense overview, leave more room for other labels. Zooming reveals longer titles.
  const spacing = Math.sqrt(width * height / Math.max(1, visible.length));
  const max = Math.min(218, width * 0.4, Math.max(94, spacing * 1.65));
  const focus = visible.find((node) => node.path === center);
  if (focus) { visible.splice(visible.indexOf(focus), 1); visible.unshift(focus); }
  for (const { x, y, r, title, id } of visible.slice(0, 180)) {
    let text = title;
    if (measure(title) > max) {
      const letters = Array.from(title);
      let low = 1, high = letters.length;
      while (high - low > 1) {
        const mid = Math.floor((high + low) / 2);
        if (measure(letters.slice(0, mid).join("") + "…") <= max) low = mid;
        else high = mid;
      }
      text = letters.slice(0, low).join("") + "…";
    }
    const w = Math.ceil(measure(text)) + 16;
    const h = 24;
    const cx = Math.max(w / 2 + 5, Math.min(width - w / 2 - 5, x));
    const dy = r + 7 + h / 2;
    const dx = r + 7 + w / 2;
    for (const [px, py] of [[cx, y + dy], [cx, y - dy], [x + dx, y], [x - dx, y]] as const) {
      const box = { x: px, y: py, w, h };
      if (px < w / 2 || px + w / 2 > width || py < h / 2 || py + h / 2 > height || taken.some((other) => overlaps(box, other))) continue;
      taken.push(box);
      result.set(id, { ...box, title: text });
      break;
    }
  }
  return result;
}
