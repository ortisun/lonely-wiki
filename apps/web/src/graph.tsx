import { forceCenter, forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY } from "d3-force";
import type { SimulationNodeDatum } from "d3-force";
import { useEffect, useMemo, useRef, useState } from "react";

import type { Graph } from "./api.ts";
import { useApi, useTitle } from "./hooks.ts";
import { kindName, relationName } from "./kind-names.ts";
import { go, pageUrl } from "./router.tsx";

interface Node extends SimulationNodeDatum {
  id: number; path: string; title: string; kind: Graph["nodes"][number]["kind"]; degree: number; x: number; y: number;
}

/** Where each document goes. The same graph always gives the same picture. */
function arrange({ nodes, edges }: Graph): { nodes: Node[]; box: [number, number, number, number] } {
  const degree = new Map<number, number>();
  for (const { from, to } of edges) for (const id of [from, to]) degree.set(id, (degree.get(id) ?? 0) + 1);
  const placed = nodes.map((node, index): Node => {
    const angle = index * 2.399963;
    const radius = 18 * Math.sqrt(index + 1);
    return { ...node, degree: degree.get(node.id) ?? 0, x: radius * Math.cos(angle), y: radius * Math.sin(angle) };
  });
  const simulation = forceSimulation(placed)
    .force("link", forceLink<Node, { source: number; target: number }>(edges.map(({ from, to }) => ({ source: from, target: to }))).id((node) => node.id).distance(170).strength(0.35))
    .force("charge", forceManyBody().strength(-900).distanceMax(900)).force("collide", forceCollide(58))
    .force("center", forceCenter(0, 0)).force("x", forceX(0).strength(0.05)).force("y", forceY(0).strength(0.07)).stop();
  simulation.tick(Math.min(300, Math.ceil(30_000 / Math.max(placed.length, 1)) + 60));
  const xs = placed.map((node) => node.x);
  const ys = placed.map((node) => node.y);
  const [left, top, right, bottom] = [Math.min(0, ...xs) - 110, Math.min(0, ...ys) - 50, Math.max(0, ...xs) + 110, Math.max(0, ...ys) + 60];
  // A small graph is drawn at its size, not blown up to fill the screen.
  const [width, height] = [Math.max(right - left, 1000), Math.max(bottom - top, 640)];
  return { nodes: placed, box: [(left + right - width) / 2, (top + bottom - height) / 2, width, height] };
}

/** One line from a document to another: the relation that someone named wins over a plain link. */
function merged(graph: Graph): Graph {
  const pairs = new Map<string, Graph["edges"][number]>();
  for (const edge of graph.edges) {
    const key = [edge.from, edge.to].sort((a, b) => a - b).join();
    const known = pairs.get(key);
    if (!known || rank(edge.relation) > rank(known.relation)) pairs.set(key, edge);
  }
  return { nodes: graph.nodes, edges: [...pairs.values()] };
}

/** The graph within some steps of one document, or the whole one. */
function around(graph: Graph, path: string | null, steps: number): Graph {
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
const rank = (relation: string) => (relation === "links" ? 0 : relation === "embeds" || relation === "draws" ? 1 : 2);

export function GraphScreen({ center }: { center: string | null }) {
  const { data, error } = useApi<Graph>("/graph");
  const [steps, setSteps] = useState(2);
  const [relationChosen, setRelation] = useState("");
  const [active, setActive] = useState<number | null>(null);
  useTitle("Graph");
  const relations = useMemo(() => [...new Set(data?.edges.map((edge) => edge.relation))].sort(), [data]);
  const shown = useMemo(() => {
    if (!data) return null;
    const filtered = relationChosen ? { ...data, edges: data.edges.filter((edge) => edge.relation === relationChosen) } : data;
    return merged(around(filtered, center, steps));
  }, [data, relationChosen, center, steps]);
  const layout = useMemo(() => (shown ? arrange(shown) : null), [shown]);
  const byId = new Map(layout?.nodes.map((node) => [node.id, node]));
  const near = new Set(active === null ? [] : [active, ...(shown?.edges.flatMap(({ from, to }) => (from === active ? [to] : to === active ? [from] : [])) ?? [])]);
  const { view, svg, ...pointer } = usePanAndZoom(layout?.box ?? [0, 0, 1, 1]);
  const centerTitle = data?.nodes.find((node) => node.path === center)?.title;
  return (
    <main className="graph-screen">
      <header>
        <h1>{centerTitle ? <>Around <a href={pageUrl(center ?? "")}>{centerTitle}</a></> : "Graph"}</h1>
        {centerTitle && <label>Steps <select value={steps} onChange={(event) => setSteps(Number(event.target.value))}>{[1, 2, 3].map((one) => <option key={one}>{one}</option>)}</select></label>}
        <label>Relation <select value={relationChosen} onChange={(event) => setRelation(event.target.value)}>
          <option value="">All</option>{relations.map((one) => <option key={one} value={one}>{relationName(one)}</option>)}</select></label>
        {centerTitle && <a className="button" href="/graph">Whole wiki</a>}
        <p className="legend quiet"><svg viewBox="-8 -8 16 16" aria-hidden="true"><circle r="6" className="node-page" /></svg> Page <svg viewBox="-8 -8 16 16" aria-hidden="true"><rect x="-6" y="-6" width="12" height="12" className="node-diagram" /></svg> Diagram</p>
      </header>
      {error && <p className="problem" role="alert">{error.message}</p>}
      {data && data.nodes.length === 0 && <p>The graph grows with the pages. <a href="/new">Write the first one</a>.</p>}
      {layout && layout.nodes.length > 0 && (
        <svg ref={svg} className="graph" viewBox={view.join(" ")} role="group" aria-label="Documents and the links between them" {...pointer}>
          {shown?.edges.map(({ from, to, relation }) => {
            const [a, b] = [byId.get(from), byId.get(to)];
            if (!a || !b) return null;
            const lit = active === from || active === to;
            const typed = rank(relation) === 2;
            return (
              <g key={`${from}:${to}:${relation}`} className={`edge ${lit ? "lit" : active === null ? "" : "dim"}`}>
                <line x1={a.x} y1={a.y} x2={b.x} y2={b.y} strokeDasharray={rank(relation) === 1 ? "3 4" : undefined} />
                {typed && (lit || relation === relationChosen) && <text x={(a.x + b.x) / 2} y={(a.y + b.y) / 2 - 4}>{relationName(relation).toLowerCase()}</text>}
              </g>
            );
          })}
          {layout.nodes.map((node) => {
            const size = 7 + Math.min(9, Math.sqrt(node.degree) * 2.4);
            return (
              <g key={node.id} transform={`translate(${node.x} ${node.y})`}><a href={pageUrl(node.path)} className={`node ${active !== null && !near.has(node.id) ? "dim" : ""} ${node.path === center ? "center" : ""}`}
                aria-label={`${node.title}, ${kindName(node.kind)}`}
                onPointerEnter={() => setActive(node.id)} onPointerLeave={() => setActive(null)} onFocus={() => setActive(node.id)} onBlur={() => setActive(null)}
                onClick={(event) => { if (pointer.moved.current) event.preventDefault(); }}
                onDoubleClick={() => go(`/graph?around=${encodeURIComponent(node.path)}`)}>
                {node.kind === "page" ? <circle r={size} className="node-page" /> : <rect x={-size * 0.9} y={-size * 0.9} width={size * 1.8} height={size * 1.8} className="node-diagram" />}
                <text y={size + 15}>{node.title.length > 28 ? `${node.title.slice(0, 27)}…` : node.title}</text>
              </a></g>
            );
          })}
        </svg>
      )}
    </main>
  );
}

type Box = [number, number, number, number];

function usePanAndZoom(box: Box) {
  const svg = useRef<SVGSVGElement>(null);
  const [view, setView] = useState<Box>(box);
  const start = useRef<{ x: number; y: number; view: Box } | null>(null);
  const moved = useRef(false);
  const key = box.join();
  useEffect(() => setView(box), [key]);
  useEffect(() => {
    const element = svg.current;
    if (!element) return;
    // React listens to the wheel passively, which cannot stop the page from moving.
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      const matrix = element.getScreenCTM()?.inverse();
      if (!matrix) return;
      const { x, y } = new DOMPoint(event.clientX, event.clientY).matrixTransform(matrix);
      const factor = Math.exp(Math.max(-60, Math.min(60, event.deltaY)) * 0.004);
      setView(([left, top, width, height]) => {
        const scale = Math.min(Math.max(width * factor, 120), box[2] * 3) / width;
        return [x - (x - left) * scale, y - (y - top) * scale, width * scale, height * scale];
      });
    };
    element.addEventListener("wheel", wheel, { passive: false });
    return () => element.removeEventListener("wheel", wheel);
  });
  return {
    svg, view, moved,
    onPointerDown: (event: React.PointerEvent) => { start.current = { x: event.clientX, y: event.clientY, view }; moved.current = false; },
    onPointerMove: (event: React.PointerEvent) => {
      const from = start.current;
      const scale = svg.current?.getScreenCTM()?.a;
      if (!from || !scale || event.buttons !== 1) return;
      const [dx, dy] = [event.clientX - from.x, event.clientY - from.y];
      if (Math.hypot(dx, dy) > 4) moved.current = true;
      if (moved.current) setView([from.view[0] - dx / scale, from.view[1] - dy / scale, from.view[2], from.view[3]]);
    },
    onPointerUp: () => { start.current = null; },
    onDragStart: (event: React.DragEvent) => event.preventDefault(),
  };
}
