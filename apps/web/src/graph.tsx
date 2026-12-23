import { forceCenter, forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY } from "d3-force";
import type { SimulationNodeDatum } from "d3-force";
import { useEffect, useMemo, useRef, useState } from "react";

import type { Graph } from "./api.ts";
import { useApi, useTitle } from "./hooks.ts";
import { Icon, KindMark } from "./icons.tsx";
import { kindName, relationName } from "./kind-names.ts";
import { go, pageUrl } from "./router.tsx";
import { plural, rich, t } from "./words.ts";

interface Node extends SimulationNodeDatum {
  id: number; path: string; title: string; kind: Graph["nodes"][number]["kind"]; degree: number; x: number; y: number;
}

/** One line between two documents, whichever way the links go. */
interface Line { from: number; to: number; relation: string; both: boolean }

/** The room between two documents that nothing links. */
const APART = 190;

const radius = (degree: number): number => 6 + Math.min(10, Math.sqrt(degree) * 2.4);

/** Where each document goes. The same graph always gives the same picture. */
function arrange({ nodes, edges }: { nodes: Graph["nodes"]; edges: readonly Line[] }): { nodes: Node[]; box: Box } {
  const degree = new Map<number, number>();
  for (const { from, to } of edges) for (const id of [from, to]) degree.set(id, (degree.get(id) ?? 0) + 1);
  const placed = nodes.map((node, index): Node => {
    const angle = index * 2.399963;
    const distance = 18 * Math.sqrt(index + 1);
    return { ...node, degree: degree.get(node.id) ?? 0, x: distance * Math.cos(angle), y: distance * Math.sin(angle) };
  });
  const linked = placed.filter((node) => node.degree > 0);
  const simulation = forceSimulation(linked)
    .force("link", forceLink<Node, { source: number; target: number }>(edges.map(({ from, to }) => ({ source: from, target: to }))).id((node) => node.id).distance(170).strength(0.35))
    .force("charge", forceManyBody().strength(-900).distanceMax(900)).force("collide", forceCollide(58))
    .force("center", forceCenter(0, 0)).force("x", forceX(0).strength(0.05)).force("y", forceY(0).strength(0.07)).stop();
  simulation.tick(Math.min(300, Math.ceil(30_000 / Math.max(linked.length, 1)) + 60));
  // The documents that nothing links wait in rows below the others, where they do not cross a line.
  const alone = placed.filter((node) => node.degree === 0);
  const [west, east, south] = [Math.min(-340, ...linked.map((node) => node.x)), Math.max(340, ...linked.map((node) => node.x)), Math.max(0, ...linked.map((node) => node.y))];
  const perRow = Math.max(1, Math.floor((east - west) / APART) + 1);
  const start = (west + east) / 2 - ((Math.min(alone.length, perRow) - 1) * APART) / 2;
  for (const [index, node] of alone.entries()) {
    node.x = start + (index % perRow) * APART;
    node.y = (linked.length ? south + 120 : 0) + Math.floor(index / perRow) * 80;
  }
  const xs = placed.map((node) => node.x);
  const ys = placed.map((node) => node.y);
  const [left, top, right, bottom] = [Math.min(0, ...xs) - 110, Math.min(0, ...ys) - 50, Math.max(0, ...xs) + 110, Math.max(0, ...ys) + 60];
  // A small graph is drawn at its size, not blown up to fill the screen. A narrow screen shows less around it.
  const room = Math.min(1000, Math.max(520, innerWidth * 1.3));
  const [width, height] = [Math.max(right - left, room), Math.max(bottom - top, room * 0.64)];
  return { nodes: placed, box: [(left + right - width) / 2, (top + bottom - height) / 2, width, height] };
}

/** One line from a document to another: the relation that someone named wins over a plain link. */
function merged(graph: Graph): { nodes: Graph["nodes"]; edges: Line[] } {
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
const STYLE = ["is-link", "is-embed", "is-named"] as const;

/** Past this many documents, only the most linked ones keep their name until the picture is near. */
const MANY = 60;
const NAMED_WHEN_MANY = 24;

export function GraphScreen({ center }: { center: string | null }) {
  const { data, error } = useApi<Graph>("/graph");
  const [steps, setSteps] = useState(2);
  const [relationChosen, setRelation] = useState("");
  const [active, setActive] = useState<number | null>(null);
  useTitle(t("Graph"));
  const relations = useMemo(() => [...new Set(data?.edges.map((edge) => edge.relation))].sort(), [data]);
  const shown = useMemo(() => {
    if (!data) return null;
    const filtered = relationChosen ? { ...data, edges: data.edges.filter((edge) => edge.relation === relationChosen) } : data;
    return merged(around(filtered, center, steps));
  }, [data, relationChosen, center, steps]);
  const layout = useMemo(() => (shown ? arrange(shown) : null), [shown]);
  // How many documents each one links to and is linked from, in the whole wiki.
  const counts = useMemo(() => {
    const found = new Map<number, { to: Set<number>; from: Set<number> }>();
    const of = (id: number) => found.get(id) ?? found.set(id, { to: new Set(), from: new Set() }).get(id)!;
    for (const { from, to } of data?.edges ?? []) { of(from).to.add(to); of(to).from.add(from); }
    return found;
  }, [data]);
  const byId = new Map(layout?.nodes.map((node) => [node.id, node]));
  const near = new Set(active === null ? [] : [active, ...(shown?.edges.flatMap(({ from, to }) => (from === active ? [to] : to === active ? [from] : [])) ?? [])]);
  const box = layout?.box ?? [0, 0, 1, 1];
  const { view, svg, zoom, fit, ...pointer } = usePanAndZoom(box);
  const centerTitle = data?.nodes.find((node) => node.path === center)?.title;
  const many = (layout?.nodes.length ?? 0) > MANY;
  const named = many ? ([...(layout?.nodes ?? [])].sort((a, b) => b.degree - a.degree)[NAMED_WHEN_MANY - 1]?.degree ?? 0) : 0;
  const close = view[2] < box[2] * 0.55;
  const shownNode = active === null ? null : byId.get(active);
  const linked = (id: number) => t("links to {to}, linked from {from}", { to: counts.get(id)?.to.size ?? 0, from: counts.get(id)?.from.size ?? 0 });
  return (
    <main className="graph-screen">
      <header>
        <div className="graph-title">
          <h1>{centerTitle ? rich("Around {title}", { title: <a href={pageUrl(center ?? "")}>{centerTitle}</a> }) : t("Graph")}</h1>
          {shown && <p className="quiet">{plural(shown.nodes.length, "{count} document", "{count} documents")}, {plural(shown.edges.length, "{count} connection", "{count} connections")}</p>}
        </div>
        {centerTitle && (
          <div className="segmented" role="group" aria-label={t("Steps from the document")}>
            <span className="quiet">{t("Steps")}</span>
            {[1, 2, 3].map((one) => <button key={one} aria-pressed={steps === one} onClick={() => setSteps(one)}>{one}</button>)}
          </div>
        )}
        <label>{t("Relation")} <select value={relationChosen} onChange={(event) => setRelation(event.target.value)}>
          <option value="">{t("All")}</option>{relations.map((one) => <option key={one} value={one}>{relationName(one)}</option>)}</select></label>
        {centerTitle && <a className="button" href="/graph">{t("Whole wiki")}</a>}
      </header>
      {error && <p className="problem" role="alert">{error.message}</p>}
      {data && data.nodes.length === 0 && <p>{rich("The graph grows with the pages. <link>Write the first one</link>.", { link: (words) => <a href="/new">{words}</a> })}</p>}
      {layout && layout.nodes.length > 0 && (
        <div className="graph-stage">
          <svg ref={svg} className="graph" viewBox={view.join(" ")} role="group" aria-label={t("Documents and the links between them")} {...pointer}>
            <defs>
              <marker id="arrow" viewBox="0 0 9 9" markerUnits="userSpaceOnUse" markerWidth="9" markerHeight="9" refX="9" refY="4.5" orient="auto-start-reverse"><path d="M0 0.5L9 4.5L0 8.5z" /></marker>
            </defs>
            {shown?.edges.map(({ from, to, relation, both }) => {
              const [a, b] = [byId.get(from), byId.get(to)];
              if (!a || !b) return null;
              const lit = active === from || active === to;
              const style = STYLE[rank(relation)];
              const [dx, dy] = [b.x - a.x, b.y - a.y];
              const length = Math.hypot(dx, dy) || 1;
              // The line stops short of each document, so that its arrow touches the edge of the shape.
              const [gapA, gapB] = [radius(a.degree) + 4, radius(b.degree) + 4];
              const cut = length > gapA + gapB + 8;
              const [x1, y1, x2, y2] = cut ? [a.x + (dx / length) * gapA, a.y + (dy / length) * gapA, b.x - (dx / length) * gapB, b.y - (dy / length) * gapB] : [a.x, a.y, b.x, b.y];
              return (
                <g key={`${from}:${to}:${relation}`} className={`edge ${style} ${lit ? "lit" : active === null ? "" : "dim"}`}>
                  <line x1={x1} y1={y1} x2={x2} y2={y2} markerEnd={lit && cut ? "url(#arrow)" : undefined} markerStart={lit && cut && both ? "url(#arrow)" : undefined} />
                  {style === "is-named" && (lit || relation === relationChosen) && <text x={(a.x + b.x) / 2} y={(a.y + b.y) / 2 - 5}>{relationName(relation).toLowerCase()}</text>}
                </g>
              );
            })}
            {layout.nodes.map((node) => {
              const size = radius(node.degree);
              const isCenter = node.path === center;
              const withName = !many || close || node.degree >= named || near.has(node.id) || isCenter;
              return (
                <g key={node.id} transform={`translate(${node.x} ${node.y})`}><a href={pageUrl(node.path)}
                  className={`node ${active !== null && !near.has(node.id) ? "dim" : ""} ${isCenter ? "center" : ""} ${active === node.id ? "active" : ""}`}
                  aria-label={`${node.title}, ${kindName(node.kind)}, ${linked(node.id)}`}
                  onPointerEnter={() => setActive(node.id)} onPointerLeave={() => setActive(null)} onFocus={() => setActive(node.id)} onBlur={() => setActive(null)}
                  onClick={(event) => { if (pointer.moved.current) event.preventDefault(); }}
                  onDoubleClick={() => go(`/graph?around=${encodeURIComponent(node.path)}`)}>
                  {(isCenter || active === node.id) && (node.kind === "page" ? <circle r={size + 5} className="halo" /> : <rect x={-size - 4} y={-size - 4} width={size * 2 + 8} height={size * 2 + 8} className="halo" />)}
                  {node.kind === "page" ? <circle r={size} className="shape node-page" /> : <rect x={-size * 0.9} y={-size * 0.9} width={size * 1.8} height={size * 1.8} className="shape node-diagram" />}
                  {withName && <text y={size + 16}>{node.title.length > 28 ? `${node.title.slice(0, 27)}…` : node.title}</text>}
                </a></g>
              );
            })}
          </svg>
          <ul className="graph-legend" aria-label={t("What the shapes and the lines mean")}>
            <li><svg viewBox="-8 -8 16 16" aria-hidden="true"><circle r="5" className="node-page" /></svg>{t("Page")}</li>
            <li><svg viewBox="-8 -8 16 16" aria-hidden="true"><rect x="-4.5" y="-4.5" width="9" height="9" className="node-diagram" /></svg>{t("Diagram")}</li>
            <li className="edge is-link"><svg viewBox="0 0 22 16" aria-hidden="true"><line x1="1" y1="8" x2="21" y2="8" /></svg>{t("Link")}</li>
            <li className="edge is-embed"><svg viewBox="0 0 22 16" aria-hidden="true"><line x1="1" y1="8" x2="21" y2="8" /></svg>{t("Embed")}</li>
            <li className="edge is-named"><svg viewBox="0 0 22 16" aria-hidden="true"><line x1="1" y1="8" x2="21" y2="8" /></svg>{t("Named relation")}</li>
          </ul>
          <div className="graph-zoom" role="group" aria-label={t("Zoom")}>
            <button className="icon-button" aria-label={t("Zoom in")} title={t("Zoom in")} onClick={() => zoom(0.7)}><Icon name="plus" /></button>
            <button className="icon-button" aria-label={t("Zoom out")} title={t("Zoom out")} onClick={() => zoom(1 / 0.7)}><Icon name="minus" /></button>
            <button className="icon-button" aria-label={t("Show the whole graph")} title={t("Show the whole graph")} onClick={fit}><Icon name="fit" /></button>
          </div>
          {shownNode && (
            <aside className="graph-card" aria-hidden="true">
              <p className="kind"><KindMark kind={shownNode.kind} />{kindName(shownNode.kind)}</p>
              <p className="name">{shownNode.title}</p>
              <p className="quiet path">{shownNode.path}</p>
              <p className="links"><span>{rich("Links to {count}", { count: <strong>{counts.get(shownNode.id)?.to.size ?? 0}</strong> })}</span><span>{rich("Linked from {count}", { count: <strong>{counts.get(shownNode.id)?.from.size ?? 0}</strong> })}</span></p>
              <p className="quiet hint">{t("Click opens it. Double-click shows what is around it.")}</p>
            </aside>
          )}
        </div>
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
  /** Nearer or farther, around the middle of what is shown. */
  const zoom = (factor: number) => setView(([left, top, width, height]) => {
    const scale = Math.min(Math.max(width * factor, 120), box[2] * 3) / width;
    return [left + (width * (1 - scale)) / 2, top + (height * (1 - scale)) / 2, width * scale, height * scale];
  });
  return {
    svg, view, moved, zoom, fit: () => setView(box),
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
