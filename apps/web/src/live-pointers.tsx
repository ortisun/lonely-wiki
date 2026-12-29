// Keep high-frequency pointer traffic out of the room, editor and preview render cycle.
import { useEffect, useRef, useState, type RefObject } from "react";
import { colorOf, stagePosition, type StageBox } from "./live-position.ts";
import "./live-pointers.css";
import type { PageHandle } from "./visual/handle.ts";

interface Point {
  surface: "chart" | "page" | "source";
  block: number; x: number; y: number; scene: string; ping: boolean; version: number;
}
interface Marker { name: string; x: number; y: number; flip: boolean; above: boolean; pulse: number }
interface Props {
  url: string; editor?: RefObject<PageHandle | null>; version: number;
  roster?: (names: string[]) => void;
  follow?: string;
  colors?: Map<string,string>;
  enabled: boolean; connected: (up: boolean) => void; name: string; view: string;
}
const frames = (work: Element) => Array.from(work.querySelectorAll<HTMLIFrameElement>(".room-player, .story > iframe"));
const blocks = (work: Element) => Array.from(work.querySelectorAll<HTMLElement>(".preview .prose > *, .reading-body .prose > *"));
const within = (box: DOMRect, x: number, y: number) => x >= box.left && x <= box.right && y >= box.top && y <= box.bottom;

function position(work: Element, editor: PageHandle | null, stages: WeakMap<HTMLIFrameElement, StageBox>, p: Point) {
  if (p.surface === "source") {
    const view = editor?.view;
    if (!view || p.block > view.state.doc.length || !view.dom.offsetHeight) return;
    const caret = view.coordsAtPos(p.block);
    if (caret) return {x: caret.left + p.x, y: caret.top + p.y};
  } else if (p.surface === "page") {
    const box = blocks(work)[p.block]?.getBoundingClientRect();
    if (box) return {x: box.left + p.x * box.width, y: box.top + p.y * box.height};
  } else {
    const frame = frames(work).find((f,i) => Number(f.dataset.block ?? i) === p.block && Number(f.dataset.version ?? p.version) === p.version);
    const stage = frame && stages.get(frame);
    const at = stage && stagePosition(stage, p);
    if (frame && at) {
      const box = frame.getBoundingClientRect();
      return {x: box.left + frame.clientLeft + at.x, y: box.top + frame.clientTop + at.y};
    }
  }
}

export function LivePointers({url, editor, version, enabled, connected, name, view, roster, follow, colors}: Props) {
  const layer = useRef<HTMLDivElement>(null);
  const [markers, draw] = useState<Marker[]>([]);
  const current = useRef(version);
  current.current = version;
  const stages = useRef(new WeakMap<HTMLIFrameElement, StageBox>()).current;
  const following = useRef(follow);
  following.current = follow;
  const look = useRef<() => void>(() => {});
  useEffect(() => { if (follow) look.current(); }, [follow]);
  const clear = useRef<() => void>(() => {});
  useEffect(() => { clear.current(); }, [view, version]);
  useEffect(() => {
    const overlay = layer.current!;
    const work = overlay.parentElement!;
    const others = new Map<string, {point: Point; expires: number}>();
    const clicks = new Map<string, {point: Point; expires: number}>();
    let socket: WebSocket | undefined;
    let stopped = false;
    let retry = 0, scheduled = 0, timer = 0, next = 0;
    let pending: Point | null = null;
    let sent = false;
    function paint() {
      scheduled = 0;
      const area = overlay.getBoundingClientRect();
      const top = Math.max(0, work.querySelector(".reading-stats:not([hidden])")?.getBoundingClientRect().bottom ?? 0);
      const source = work.querySelector(".cm-scroller")?.getBoundingClientRect();
      const preview = work.querySelector(".preview")?.getBoundingClientRect() ?? area;
      const result: Marker[] = [];
      for (const group of [others, clicks]) for (const [who, {point, expires}] of group) {
        if (expires < performance.now()) { group.delete(who); continue; }
        const pane = point.surface === "source" ? source : preview;
        if (!pane || !pane.width || !pane.height || point.version !== current.current) continue;
        const at = position(work, editor?.current ?? null, stages, point);
        if (!at || at.y < top || !within(pane, at.x, at.y)) continue;
        result.push({name:who, x:at.x - area.left, y:at.y - area.top, flip: area.right - at.x < 140, above: area.bottom - at.y < 50, pulse: group === clicks ? expires : 0});
      }
      draw(result);
    }
    function repaint() { if (!scheduled) scheduled = requestAnimationFrame(paint); }
    function reveal(point: Point) {
      if (point.version !== current.current) return;
      if (point.surface === "source") {
        const code = editor?.current?.view;
        if (!code || point.block > code.state.doc.length) return;
        const box = code.coordsAtPos(point.block);
        const pane = code.scrollDOM.getBoundingClientRect();
        if (!box || box.top < pane.top || box.bottom > pane.bottom) {
          const line = code.lineBlockAt(point.block);
          code.scrollDOM.scrollTop = line.top - pane.height / 2;
        }
        return;
      }
      const element = point.surface === "page" ? blocks(work)[point.block] : frames(work)[point.block];
      if (!element) return;
      const rect = element.getBoundingClientRect();
      const pane = work.querySelector(".preview")?.getBoundingClientRect();
      if (rect.top < (pane?.top ?? 0) || rect.bottom > (pane?.bottom ?? innerHeight)) {
        element.scrollIntoView({block:"center",inline:"nearest"});
      }
    }
    look.current = () => {
      const last = others.get(following.current ?? "");
      if (last) reveal(last.point);
    };
    function connect() {
      const address = new URL("/api" + url + "/pointers", location.href);
      address.protocol = location.protocol === "https:" ? "wss:" : "ws:";
      socket = new WebSocket(address);
      socket.onopen = () => connected(true);
      socket.onmessage = event => {
        const { name: who, point, people } = JSON.parse(event.data) as {name: string; point: Point | null; people?: string[]};
        if (stopped) return;
        if (people) { roster?.(people); return; }
        if (who === name) return;
        if (point && following.current === who) reveal(point);
        if (point?.ping) clicks.set(who, {point, expires: performance.now() + 820});
        if (point) others.set(who, {point, expires: performance.now() + 5000});
        else others.delete(who);
        repaint();
      };
      socket.onclose = () => {
        if (stopped) return;
        connected(false);
        roster?.([]);
        others.clear();
        clicks.clear();
        repaint();
        retry = window.setTimeout(connect, 1800);
      };
    }
    function flush() {
      timer = 0;
      if (socket?.readyState !== WebSocket.OPEN || socket.bufferedAmount > 4096) return;
      if (pending || sent) socket.send(JSON.stringify(pending));
      sent = Boolean(pending);
      next = performance.now() + 33;
    }
    function send(point: Point | null) {
      pending = point;
      if (!point || point.ping) { clearTimeout(timer); flush(); }
      else if (!timer) timer = window.setTimeout(flush, Math.max(0, next - performance.now()));
    }
    function leave() { send(null); }
    clear.current = () => { leave(); repaint(); };
    function pointer(e: PointerEvent) {
      if (!enabled || !(e.target instanceof Element)) return;
      const x = e.clientX, y = e.clientY;
      const base = {version: current.current, ping: e.type === "pointerdown", scene: ""};
      const code = editor?.current?.view;
      if (code && e.target.closest(".cm-scroller")) {
        const block = code.posAtCoords({x,y});
        const box = block === null ? null : code.coordsAtPos(block);
        if (box && block !== null) return send({...base, surface:"source", block, x:x-box.left, y:y-box.top});
      }
      if (e.target.closest(".preview .prose, .reading-body .prose")) {
        const list = blocks(work);
        const block = list.findIndex(b => b.contains(e.target as Node));
        const box = list[block]?.getBoundingClientRect();
        if (box?.width && box.height && within(box,x,y)) return send({...base, surface:"page", block, x:(x-box.left)/box.width, y:(y-box.top)/box.height});
      }
      leave();
    }
    function stage(e: MessageEvent) {
      if (!e.data?.roomStage || e.origin !== "null") return;
      const frame = frames(work).find(f => f.contentWindow === e.source);
      if (!frame) return;
      const { box, x, y, ping, leave: left } = e.data;
      if (box) { stages.set(frame, box); repaint(); return; }
      if (!enabled) return;
      const stage = stages.get(frame);
      if (left || !stage || !Number.isFinite(x) || !Number.isFinite(y)) return leave();
      send({surface:"chart", block:Number(frame.dataset.block ?? frames(work).indexOf(frame)), version:Number(frame.dataset.version ?? current.current), scene:stage.scene, x, y, ping:!!ping});
    }
    // Listen for camera changes even before someone turns on sharing.
    window.addEventListener("message", stage);
    if (enabled) connect();
    const resize = new ResizeObserver(repaint);
    resize.observe(work);
    work.addEventListener("pointermove", pointer, true);
    work.addEventListener("pointerdown", pointer, true);
    work.addEventListener("pointerleave", leave);
    work.addEventListener("pointercancel", leave);
    document.addEventListener("scroll", repaint, true);
    document.addEventListener("visibilitychange", leave);
    const expiry = window.setInterval(() => {
      if ([...others.values(), ...clicks.values()].some(o => o.expires < performance.now())) repaint();
    }, 500);
    return () => {
      stopped = true;
      clearTimeout(timer);
      clearTimeout(retry);
      clearInterval(expiry);
      cancelAnimationFrame(scheduled);
      resize.disconnect();
      window.removeEventListener("message", stage);
      work.removeEventListener("pointermove", pointer, true);
      work.removeEventListener("pointerdown", pointer, true);
      work.removeEventListener("pointerleave", leave);
      work.removeEventListener("pointercancel", leave);
      document.removeEventListener("scroll", repaint, true);
      document.removeEventListener("visibilitychange", leave);
      socket?.close();
      connected(false);
      roster?.([]);
      draw([]);
    };
  }, [url, name, editor, connected, enabled, roster]);
  return <div ref={layer} className="room-pointers" aria-hidden="true">
    {markers.map(m => m.pulse ? <i key={"pulse-" + m.pulse + m.name} className="room-pulse" style={{color:colors?.get(m.name) ?? colorOf(m.name), left:m.x, top:m.y}} />
      : <div key={m.name} className="room-pointer"
      style={{color:colors?.get(m.name) ?? colorOf(m.name), transform:"translate3d(" + m.x + "px," + m.y + "px,0)"}}>
      <svg width="24" height="27" viewBox="0 0 24 27"><path fill="currentColor" stroke="white" strokeWidth="1.6" strokeLinejoin="round" d="M1 1L21 15L12 16L7 25Z" /></svg>
      <span style={{ backgroundColor:colors?.get(m.name) ?? colorOf(m.name), right:m.flip ? 2 : undefined, bottom:m.above ? 2 : undefined }}>{m.name}</span>
    </div>)}
  </div>;
}
