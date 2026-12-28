import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

import type { Graph } from "./api.ts";
import { Picker } from "./controls.tsx";
import { documentsFor } from "./document-search.ts";
import { type Point, type View, arrange, around, fit, labels, merged, project, rank, zoomAt } from "./graph-layout.ts";
import { useApi, useTitle } from "./hooks.ts";
import { Icon, KindMark } from "./icons.tsx";
import { kindName, relationName } from "./kind-names.ts";
import { pageUrl } from "./router.tsx";
import { plural, rich, t } from "./words.ts";

const STYLE = ["is-link", "is-embed", "is-named"] as const;

export function GraphScreen({ center }: { center: string | null }) {
  const { data, error } = useApi<Graph>("/graph");
  const [steps, setSteps] = useState(2);
  const [relationChosen, setRelation] = useState("");
  const [hover, setHover] = useState<number | null>(null);
  const [pinned, pin] = useState<number | null>(null);
  const [query, search] = useState("");
  const [index, setIndex] = useState(0);
  const card = useRef<HTMLElement>(null);
  const opener = useRef<Element | null>(null);
  useTitle(t("Graph"));
  const relations = useMemo(() => [...new Set(data?.edges.map((edge) => edge.relation))].sort(), [data]);
  const shown = useMemo(() => {
    if (!data) return null;
    const filtered = relationChosen ? { ...data, edges: data.edges.filter((edge) => edge.relation === relationChosen) } : data;
    return merged(around(filtered, center, steps));
  }, [data, relationChosen, center, steps]);
  const layout = useMemo(() => (shown ? arrange(shown, center) : []), [shown, center]);
  // How many documents each one links to and is linked from, in the whole wiki.
  const counts = useMemo(() => {
    const found = new Map<number, { to: Set<number>; from: Set<number> }>();
    const of = (id: number) => found.get(id) ?? found.set(id, { to: new Set(), from: new Set() }).get(id)!;
    for (const { from, to } of data?.edges ?? []) { of(from).to.add(to); of(to).from.add(from); }
    return found;
  }, [data]);
  const { svg, size, view, setView, zoom, moved, ...pointer } = usePanAndZoom(layout);
  const points = useMemo(() => project(layout, size, view), [layout, size, view]);
  const names = useMemo(() => labels(points, size, measureTitle, center), [points, size, center]);
  const byId = new Map(points.map((node) => [node.id, node]));
  const term = query.trim();
  const matches = useMemo(() => documentsFor(term, layout), [term, layout]);
  const hits = new Set(matches.map((node) => node.id));
  const match = matches[index];
  const active = pinned ?? hover ?? match?.id ?? null;
  const near = new Set(active === null ? [] : [active, ...(shown?.edges.flatMap(({ from, to }) => (from === active ? [to] : to === active ? [from] : [])) ?? [])]);
  const centerTitle = data?.nodes.find((node) => node.path === center)?.title;
  const selected = active === null ? null : byId.get(active);
  const linked = (id: number) => t("links to {to}, linked from {from}", { to: counts.get(id)?.to.size ?? 0, from: counts.get(id)?.from.size ?? 0 });
  useEffect(() => { pin(null); setHover(null); search(""); setIndex(0); }, [layout]);
  function inspect(id: number, source: Element) {
    opener.current = source;
    pin(id);
    requestAnimationFrame(() => card.current?.querySelector("a")?.focus({ preventScroll: true }));
  }
  function dismiss() {
    pin(null);
    search("");
    if (opener.current instanceof HTMLElement || opener.current instanceof SVGElement) opener.current.focus({ preventScroll: true });
    setHover(null);
  }
  return (
    <main className="graph-screen" onKeyDown={(event) => {
      if (event.key === "Escape") { if (pinned !== null) dismiss(); else { search(""); setHover(null); } }
    }}>
      <header>
        <div className="graph-title">
          <h1>{centerTitle ? rich("Around {title}", { title: <a href={pageUrl(center ?? "")}>{centerTitle}</a> }) : t("Graph")}</h1>
          <p className="quiet" role="status">{term
            ? match ? t("Result {index} of {total}", { index: index + 1, total: matches.length }) : t("No matching documents")
            : shown && <>{plural(shown.nodes.length, "{count} document", "{count} documents")} · {plural(shown.edges.length, "{count} connection", "{count} connections")}</>}</p>
        </div>
        {centerTitle && <>
          <div className="segmented" role="group" aria-label={t("Steps from the document")}>
            <span className="quiet">{t("Steps")}</span>
            {[1, 2, 3].map((one) => <button key={one} aria-pressed={steps === one} onClick={() => setSteps(one)}>{one}</button>)}
          </div>
          <a className="button" href="/graph">{t("Whole wiki")}</a>
        </>}
        <div className="graph-search">
          <Icon name="search" />
          <span className="hidden" id="graph-search-help">{t("Use the up and down arrows to move between results. Enter shows the details.")}</span>
          <input type="search" aria-describedby="graph-search-help" aria-label={t("Find in graph")} placeholder={t("Find in graph")} value={query}
            onChange={(event) => { search(event.target.value); setIndex(0); pin(null); setHover(null); setView(fit); }}
            onKeyDown={(event) => {
              if (!match) return;
              if (event.key === "Enter") inspect(match.id, event.currentTarget);
              if (event.key === "ArrowUp" || event.key === "ArrowDown") {
                event.preventDefault();
                pin(null);
                setHover(null);
                setIndex((index + (event.key === "ArrowUp" ? -1 : 1) + matches.length) % matches.length);
              }
            }} />
        </div>
        <Picker label={t("Relation")} value={relationChosen} onChange={setRelation}
          options={[{ value: "", label: t("All"), icon: "graph" }, ...relations.map((one) => ({ value: one, label: relationName(one), icon: "link" as const }))]} />
      </header>
      {error && <p className="problem" role="alert">{error.message}</p>}
      {data && data.nodes.length === 0 && <p>{rich("The graph grows with the pages. <link>Write the first one</link>.", { link: (words) => <a href="/new">{words}</a> })}</p>}
      {shown && points.length > 0 && <>
        <div className="graph-stage">
          <svg ref={svg} className="graph" role="group" aria-label={t("Documents and the links between them")} {...pointer}
            onClick={(event) => { if (!moved.current && event.target === svg.current) { pin(null); setHover(null); search(""); } }}>
            <defs>
              <marker id="arrow" viewBox="0 0 9 9" markerUnits="userSpaceOnUse" markerWidth="9" markerHeight="9" refX="9" refY="4.5" orient="auto-start-reverse"><path d="M0 0.5L9 4.5L0 8.5z" /></marker>
            </defs>
            {shown.edges.map(({ from, to, relation, both }) => {
              const a = byId.get(from), b = byId.get(to);
              if (!a || !b) return null;
              const lit = active === from || active === to;
              const style = STYLE[rank(relation)];
              const { d, cut, x, y } = connection(a, b);
              return (
                <g key={from + ":" + to} className={["edge", style, lit ? "lit" : active !== null || term ? "dim" : ""].join(" ")}>
                  <path d={d} markerEnd={lit && cut ? "url(#arrow)" : undefined} markerStart={lit && cut && both ? "url(#arrow)" : undefined} />
                  {style === "is-named" && (lit || relation === relationChosen) && <text x={x} y={y - 5}>{relationName(relation).toLowerCase()}</text>}
                </g>
              );
            })}
            {points.map((node) => {
              const { id, r, x, y } = node;
              const label = names.get(id);
              const page = node.kind === "page";
              const dim = active !== null ? !near.has(id) && !hits.has(id) : term !== "";
              const classes = ["node", page ? "page" : "diagram", dim ? "dim" : "", node.path === center ? "center" : "", active === id ? "active" : ""];
              return (
                <g key={id} className={classes.join(" ")}
                  onPointerEnter={(event) => { if (!event.buttons && event.pointerType !== "touch") setHover(id); }}
                  onPointerLeave={() => setHover(null)}>
                  <g transform={"translate(" + x + " " + y + ")"} role="button" tabIndex={0} aria-expanded={pinned === id}
                    aria-label={[node.title, kindName(node.kind), linked(id)].join(", ")}
                    onFocus={(event) => {
                      if (!event.currentTarget.matches(":focus-visible")) return;
                      pin(null);
                      setHover(id);
                      if (x < r || x > size.width - r || y < r || y > size.height - r) {
                        setView({ ...view, x: view.x + size.width / 2 - x, y: view.y + size.height / 2 - y });
                      }
                    }} onBlur={() => setHover(null)}
                    onClick={(event) => { if (!moved.current) inspect(id, event.currentTarget); }}
                    onKeyDown={(event) => {
                      if (event.key === "Enter" || event.key === " ") { event.preventDefault(); inspect(id, event.currentTarget); }
                    }}>
                    <circle r={Math.max(14, r + 4)} fill="transparent" />
                    <rect className="halo" x={-r - 4} y={-r - 4} width={2 * r + 8} height={2 * r + 8} rx={page ? r + 4 : r * 0.48} />
                    <rect className="shape" x={-r} y={-r} width={2 * r} height={2 * r} rx={page ? r : r * 0.32} />
                    {r >= 10 && <g transform={"translate(" + -r * 0.66 + " " + -r * 0.66 + ")"}>
                      <Icon name={page ? "file" : "graph"} size={r * 1.32} />
                    </g>}
                  </g>
                  {label && <a href={pageUrl(node.path)} tabIndex={-1} aria-label={node.title}
                    onClick={(event) => { if (moved.current) event.preventDefault(); }}>
                    <rect className="caption" x={label.x - label.w / 2} y={label.y - label.h / 2} width={label.w} height={label.h} rx="6" />
                    <text x={label.x} y={label.y + 4.5}>{label.title}</text>
                  </a>}
                </g>
              );
            })}
          </svg>
          {selected && <aside ref={card} className={["graph-card", pinned === null ? "preview" : "", selected.x > size.width / 2 ? "left" : "", selected.y < size.height / 2 ? "bottom" : ""].join(" ")}
            aria-hidden={pinned === null} aria-label={selected.title}>
            {pinned !== null && <button className="icon-button" aria-label={t("Close")} onClick={dismiss}><Icon name="close" /></button>}
            <p className="kind"><KindMark kind={selected.kind} />{kindName(selected.kind)}</p>
            <p className="name">{selected.title}</p>
            <p className="quiet path">{selected.path}</p>
            <p className="links"><span>{rich("Links to {count}", { count: <strong>{counts.get(selected.id)?.to.size ?? 0}</strong> })}</span><span>{rich("Linked from {count}", { count: <strong>{counts.get(selected.id)?.from.size ?? 0}</strong> })}</span></p>
            {pinned === null ? <p className="hint quiet">{t("Select the shape to explore its links.")}</p> : <div className="actions">
              <a className="button primary" href={pageUrl(selected.path)}><Icon name="open" />{t("Open")}</a>
              {selected.path !== center && <a className="button" href={"/graph?around=" + encodeURIComponent(selected.path)}><Icon name="graph" />{t("Explore links")}</a>}
            </div>}
          </aside>}
        </div>
        <footer className="graph-footer">
          <ul className="graph-legend" aria-label={t("What the shapes and the lines mean")}>
            <li><KindMark kind="page" />{t("Page")}</li>
            <li><KindMark kind="mermaid" />{t("Diagram")}</li>
            <li className="is-link">{t("Link")}</li>
            <li className="is-embed">{t("Embed")}</li>
            <li className="is-named">{t("Named relation")}</li>
          </ul>
          <div className="graph-zoom" role="group" aria-label={t("Zoom")}>
            <button className="icon-button" aria-label={t("Zoom out")} title={t("Zoom out")} disabled={view.zoom <= 0.5} onClick={() => zoom(0.8)}><Icon name="minus" /></button>
            <span>{Math.round(view.zoom * 100)}%</span>
            <button className="icon-button" aria-label={t("Zoom in")} title={t("Zoom in")} disabled={view.zoom >= 12} onClick={() => zoom(1.25)}><Icon name="plus" /></button>
            <button className="icon-button" aria-label={t("Show the whole graph")} title={t("Show the whole graph")} onClick={() => setView(fit)}><Icon name="fit" /></button>
          </div>
        </footer>
      </>}
    </main>
  );
}

const pen = document.createElement("canvas").getContext("2d");
function measureTitle(title: string) {
  if (!pen) return title.length * 8;
  pen.font = '600 13px "IBM Plex Sans Variable", system-ui';
  return pen.measureText(title).width;
}

function connection(a: Point, b: Point) {
  const dx = b.x - a.x, dy = b.y - a.y;
  const length = Math.hypot(dx, dy) || 1;
  const cut = length > a.r + b.r + 20;
  const start = cut ? (a.r + 5) / length : 0;
  const end = cut ? (b.r + 5) / length : 0;
  const bend = Math.min(22 / length, 0.1);
  const x = (a.x + b.x) / 2, y = (a.y + b.y) / 2;
  const d = `M${a.x + dx * start} ${a.y + dy * start} Q${x - dy * bend} ${y + dx * bend} ${b.x - dx * end} ${b.y - dy * end}`;
  return { d, cut, x: x - dy * bend / 2, y: y + dx * bend / 2 };
}

function usePanAndZoom(layout: ReturnType<typeof arrange>) {
  const svg = useRef<SVGSVGElement>(null);
  const [view, setView] = useState(fit);
  const [size, setSize] = useState({ width: 1, height: 1 });
  const start = useRef<{ x: number; y: number; view: View } | null>(null);
  const moved = useRef(false);
  useLayoutEffect(() => {
    const element = svg.current;
    if (!element) return;
    const resize = () => {
      setSize({ width: Math.max(1, element.clientWidth), height: Math.max(1, element.clientHeight) });
      setView(fit);
    };
    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(element);
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      const rect = element.getBoundingClientRect();
      const factor = Math.exp(-Math.max(-60, Math.min(60, event.deltaY)) * 0.004);
      setView((now) => zoomAt(now, factor, event.clientX - rect.left - rect.width / 2, event.clientY - rect.top - rect.height / 2));
    };
    element.addEventListener("wheel", wheel, { passive: false });
    return () => { observer.disconnect(); element.removeEventListener("wheel", wheel); };
  }, [layout]);
  return {
    svg, size, view, setView, moved, zoom: (factor: number) => setView(zoomAt(view, factor, 0, 0)),
    onPointerDown: (event: React.PointerEvent) => {
      if (event.button !== 0) return;
      start.current = { x: event.clientX, y: event.clientY, view };
      moved.current = false;
    },
    onPointerMove: (event: React.PointerEvent) => {
      const from = start.current;
      if (!from || event.buttons !== 1) return;
      const dx = event.clientX - from.x, dy = event.clientY - from.y;
      if (!moved.current && Math.hypot(dx, dy) > 4) {
        moved.current = true;
        event.currentTarget.setPointerCapture(event.pointerId);
      }
      if (moved.current) setView({ ...from.view, x: from.view.x + dx, y: from.view.y + dy });
    },
    onPointerUp: () => { start.current = null; },
    onPointerCancel: () => { start.current = null; },
    onDragStart: (event: React.DragEvent) => event.preventDefault(),
  };
}
