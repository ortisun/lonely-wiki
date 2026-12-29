import { lazy, Suspense, useEffect, useRef, useState } from "react";
import * as Y from "yjs";
import { ApiError, type DocumentEntry, type Me, type WikiDocument, get, post, query } from "./api.ts";
import { Lines } from "./compare.tsx";
import { diagramBlocks } from "@wiki-pp/core/blocks";
import { RoomFrame } from "./diagrams/view.tsx";
import { PagePreview } from "./edit.tsx";
import { useAction, useApi, useDebounced, useTitle, when } from "./hooks.ts";
import { Icon } from "./icons.tsx";
import { LivePointers } from "./live-pointers.tsx";
import { colorOf } from "./live-position.ts";
import { LiveDraft, type Presence, encode, locate, targetsIn } from "./room.ts";
import { go, pageUrl, setUnsaved } from "./router.tsx";
import TextEditor from "./text-editor.tsx";
import { useScreenTheme } from "./theme.ts";
import type { PageHandle } from "./visual/handle.ts";
import { t } from "./words.ts";
import "./rooms.css";

const ChartTools = lazy(() => import("./diagrams/chart-tools.tsx"));

type Props = { me: Me; route: string; path: string | null; documents: readonly DocumentEntry[] };
interface Message {
  id: number; name: string; created_at: string; version: number; text: string; target: string;
  provider: string | null; applied_by: string | null; resolved: boolean; answer: string | null; suggestion: string | null; outcome: string | null;
}
interface Room {
  id: number; title: string; role: string; mine: boolean; path: string; kind: string; base: number; current: number;
  version: number; draft?: string; closed: boolean; status: string | null; proposal: number | null;
  members: {name: string; role: string}[]; online: Presence[]; messages: Message[]; updated_at: string;
}
const roleName = (role: string) => role === "author" ? t("Author") : role === "reviewer" ? t("Reviewer") : t("Observer");
const status = (room: Room) => room.closed ? t("Archived") : room.status === "proposed" ? t("In review") :
  room.status === "published" ? t("Published") : room.status === "rejected" ? t("Changes requested") : t("Draft");

export default function Rooms(props: Props) {
  return props.route ? <RoomScreen {...props} /> : <Lobby {...props} />;
}

function Lobby({ me, path, documents }: Props) {
  useTitle(t("My rooms"));
  const list = useApi<Room[]>("/rooms");
  const [title, name] = useState("");
  const [source, choose] = useState(path ?? "");
  const { run, busy, error } = useAction();
  return <main className="screen lobby">
    <h1>{t("My rooms")}</h1>
    <p className="quiet">{t("Write and rehearse together. Only invited people can open a draft.")}</p>
    {me.can.propose && <form className="room-start" onSubmit={event => {
      event.preventDefault();
      void run(async () => {
        const result = await post<{id: number}>("/rooms", { title, path: source });
        go("/rooms/" + result.id);
      });
    }}>
      <h2>{t("Prepare together")}</h2>
      <label>{t("Page or story")}<select required value={source} onChange={e => choose(e.target.value)}>
        <option value="">{t("Choose a document")}</option>
        {documents.filter(d => d.kind === "page" || d.kind === "lonely-chart").map(d => <option key={d.id} value={d.path}>{d.path}</option>)}
      </select></label>
      <label>{t("Room name")}<input required maxLength={120} value={title} onChange={e => name(e.target.value)} /></label>
      <div><button className="primary" disabled={busy || !source || !title.trim()}><Icon name="plus" />{t("Create room")}</button></div>
    </form>}
    {(error || list.error) && <p className="problem" role="alert">{error || list.error?.message}</p>}
    {list.data?.length === 0 && <p>{t("No rooms yet.")}</p>}
    {list.data?.map(r => <a className="room-row" key={r.id} href={"/rooms/" + r.id}>
      <span><strong>{r.title}</strong><small>{r.path} · {when(r.updated_at)}</small></span>
      <span>{status(r)} <Icon name="chevron" /></span>
    </a>)}
  </main>;
}

function useDraft(url: string, name: string, scene: string, tab: string) {
  const [room, setRoom] = useState<Room | null>(null);
  const [content, setContent] = useState("");
  const [dirty, mark] = useState(false);
  const [problem, warn] = useState("");
  const [live] = useState(() => new LiveDraft(name, () => { mark(true); setUnsaved(true); }));
  const typing = useRef(0);
  const showing = useRef({scene, tab});
  showing.current = {scene, tab};
  useEffect(() => {
    let ended = false;
    let timer = 0;
    let paused = false;
    async function tick() {
      try {
        const count = live.pending.length;
        if (count && !paused) {
          try {
            await post(url, { action: "update", update: encode(Y.mergeUpdates(live.pending)) });
            live.pending.splice(0, count);
          } catch (error) {
            if (!(error instanceof ApiError) || ![400,403,409].includes(error.status)) throw error;
            paused = true;
            warn(error.message);
          }
        }
        if (ended) return;
        const data = await post<Room>(url, { action: "sync", version: live.version, ...showing.current, typing: typing.current > Date.now(),
          client: live.doc.clientID, cursor: live.awareness.getLocalState()?.cursor ?? null });
        if (ended) return;
        live.receive(data.version, data.draft, data.online);
        setContent(live.text.toString());
        setRoom(data);
        if (!paused) warn("");
        if (!live.pending.length) { mark(false); setUnsaved(false); }
      } catch (error) {
        if (ended) return;
        warn(error instanceof Error ? error.message : String(error));
        if (error instanceof ApiError && [401,403,404].includes(error.status)) {
          setRoom(null);
          return;
        }
      }
      if (!ended) timer = window.setTimeout(() => void tick(), live.pending.length ? 300 : 1000);
    }
    void tick();
    return () => { ended = true; clearTimeout(timer); live.destroy(); setUnsaved(false); };
  }, [live, url]);
  return { live, room, content, setContent, dirty, problem, typing };
}

function RoomScreen({ me, route, documents }: Props) {
  const url = "/rooms/" + encodeURIComponent(route);
  const [target, focus] = useState("");
  const [follow, track] = useState("");
  const [tab, show] = useState<"source" | "preview" | "review">("source");
  const { room, live, content, setContent, dirty, problem, typing } = useDraft(url, me.name, tab === "preview" && target.startsWith("scene:") ? target : "", tab);
  const [pointers, share] = useState(true);
  const [connected, setConnected] = useState(false);
  const [people, manage] = useState(false);
  const [copied, copy] = useState(false);
  const [chat, write] = useState("");
  const [invite, setInvite] = useState("");
  const [role, assign] = useState("author");
  const [message, describe] = useState("");
  const [before, compare] = useState<{text: string; current: number; version: number} | null>(null);
  const [ai, ask] = useState(false);
  const [provider, choose] = useState("");
  const [aiError, setAiError] = useState("");
  const models = useApi<{providers: {id: string; model: string}[]}>(ai ? "/assistant" : null);
  const editor = useRef<PageHandle | null>(null);
  const feed = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const box = feed.current;
    if (box) box.scrollTop = box.scrollHeight;
  }, [room?.messages.at(-1)?.id]);
  const { busy, error, run } = useAction();
  const theme = useScreenTheme();
  const version = useDebounced(room?.version ?? 0, 550);
  useTitle(room?.title ?? t("My rooms"));
  const story = room?.kind === "lonely-chart";
  const link = locate(target, content, story);
  const presenter = room?.online.find(p => p.name === follow);
  useEffect(() => {
    if (!follow) return;
    if (!presenter) { track(""); return; }
    if (presenter.version !== room?.version) return;
    if (presenter.tab === "source") show("source");
    if (presenter.tab === "preview") {
      if (presenter.scene && !locate(presenter.scene, content, story)) return;
      focus(presenter.scene);
      show("preview");
    }
  }, [follow, presenter?.tab, presenter?.scene, presenter?.version, room?.version, content, story]);
  if (!room) return <main className="screen"><a href="/rooms">{t("My rooms")}</a>
    <p role="status">{problem || t("Opening room…")}</p>
    {dirty && <textarea readOnly value={content} aria-label={t("Unsent draft")} />}</main>;
  const author = room.role === "author";
  const editing = author && !room.closed && !["published","proposed"].includes(room.status ?? "");
  const ready = editing && !dirty && !problem && !busy;
  const scenes = targetsIn(content, story);
  const blocks = story ? [] : diagramBlocks(content).filter(b => b.kind === "lonely-chart");
  const player = (block: number, scene = "") => block < 0 || !version ? null :
    <iframe title={t("Story preview")} className="room-player" data-version={version} data-block={block} sandbox="allow-scripts" allow="fullscreen"
      src={query("/api" + url + "/frame", { version: String(version), theme, block: String(block), scene })} />;
  const model = provider || models.data?.providers[0]?.id || "";
  const act = (action: string, fields: Record<string, unknown> = {}) => run(async () => {
    await post(url, { action, ...fields });
    if (action === "delete") go("/rooms");
    if (action === "member") setInvite("");
  });
  const jump = (value: string) => {
    track("");
    focus(value);
    const pin = locate(value, content, story);
    if (!pin) return;
    if (pin.block >= 0) { show("preview"); return; }
    show("source");
    requestAnimationFrame(() => {
      const view = editor.current?.view;
      if (view && pin.to <= view.state.doc.length) {
        view.dispatch({ selection: { anchor: pin.from, head: pin.to }, scrollIntoView: true });
        view.focus();
      }
    });
  };
  const openReview = () => run(async () => {
    const doc = await get<WikiDocument>(query("/document", {path: room.path}));
    compare({ text: doc.content, current: doc.revision, version: room.version });
    show("review"); track("");
  });
  const send = () => {
    typing.current = 0;
    if (ai) {
      if (!ready || !model || !confirm(t("Send the entire room draft and this question to {model}? No other messages are sent.", { model }))) return;
      setAiError("");
      void post(url, { action: "ask", provider: model, text: chat, version: room.version })
        .catch((e: Error) => { setAiError(e.message); });
      write(""); ask(false);
    } else void run(async () => {
      await post(url, { action: "say", text: chat, target: target || null });
      write(""); focus("");
    });
  };
  const play = story || (link && link.block >= 0);
  const upToDate = before && before.current === room.current && before.version === room.version;
  return <main className="room">
    <header className="room-head">
      <div><a href="/rooms">{t("My rooms")}</a> / <a href={pageUrl(room.path)}>{room.path}</a>
        <h1>{room.title}</h1></div>
      <div className="actions">
        <span role="status" className="room-state">{problem ? t("Waiting to sync") : dirty ? t("Saving…") : editing ? t("Draft saved") : status(room)}</span>
        <button aria-pressed={people} onClick={() => manage(!people)}><Icon name="plus" />{t("People")} ({room.members.length})</button>
        <button onClick={() => void run(async () => { await navigator.clipboard.writeText(location.href); copy(true); })}>{copied ? t("Copied") : t("Copy link")}</button>
        {room.proposal && <a className="button" href={"/changes/" + room.proposal}>{status(room)} #{room.proposal}</a>}
        {editing && <button className="primary" disabled={!ready} onClick={() => void openReview()}>{t("Review draft")}</button>}
      </div>
    </header>
    {(error || problem || aiError) && <div className="problem" role="alert">{error || problem || aiError}</div>}
    {people && <section className="room-people">
      <p>{t("Members see the entire document and earlier messages. The link alone grants no access.")}</p>
      {room.mine && !room.closed && <form className="actions" onSubmit={e => { e.preventDefault(); void act("member", {name: invite, role}); }}>
        <input required placeholder={t("Account name")} aria-label={t("Account name")} value={invite} onChange={e => setInvite(e.target.value)} />
        <select aria-label={t("Room role")} value={role} onChange={e => assign(e.target.value)}>
          {["author","reviewer","observer"].map(r => <option key={r} value={r}>{roleName(r)}</option>)}
        </select>
        <button className="primary" disabled={busy || !invite.trim()}>{t("Invite or update")}</button>
      </form>}
      {room.members.map(m => <div key={m.name} className="actions">
        <strong>{m.name}</strong> {roleName(m.role)}
        {room.mine && m.name !== me.name && <button disabled={busy} onClick={() => void act("member",{name:m.name,role:"remove"})}>{t("Remove")}</button>}
      </div>)}
      {room.mine && room.status !== "proposed" && <button className="danger" disabled={busy || dirty} onClick={() => {
        if (confirm(room.closed ? t("Delete the draft and conversation permanently?") : t("Archive this room and stop editing?"))) void act(room.closed ? "delete" : "close");
      }}>{room.closed ? t("Delete room") : t("Archive room")}</button>}
    </section>}
    {problem && dirty && <textarea readOnly value={content} aria-label={t("Unsent draft")} />}
    <div className="room-grid">
      <section className="room-work">
        <div className="room-bar">
          <button aria-pressed={tab === "source"} onClick={() => { show("source"); track(""); }}>{t("Source")}</button>
          <button aria-pressed={tab === "preview"} onClick={() => { show("preview"); track(""); }}>{t("Preview")}</button>
          {scenes.length > 0 && <select aria-label={t("Scene")} value={target.startsWith("scene:") ? target : ""} onChange={e => jump(e.target.value)}>
            <option value="">{t("Choose a scene")}</option>
            {scenes.map(s => <option key={s.from} value={"scene:" + s.id}>{s.id}</option>)}
          </select>}
          {!room.closed && <button className="room-sharing" aria-pressed={pointers} onClick={() => share(!pointers)}
            title={t("Share your pointer and see others in the draft and preview")}>
            <svg width="16" height="16" viewBox="0 0 20 20" aria-hidden="true"><path d="M3 2L17 12L10 12L7 18Z" stroke="currentColor" fill={connected ? "currentColor" : "none"} strokeLinejoin="round" strokeWidth="1.6" /></svg>
            {pointers ? connected ? t("Live pointers") : t("Connecting pointers…") : t("Pointers off")}
          </button>}
          {follow && <button onClick={() => track("")}>{t("Following")} {follow} ×</button>}
          <small>v{room.version} · {roleName(room.role)}</small>
        </div>
        {editing && story && tab === "source" && <Suspense fallback={null}><ChartTools text={editor} /></Suspense>}
        <div hidden={tab !== "source"} className="room-source">
          <TextEditor key={editing ? "edit" : "read"} readOnly={!editing} content={content} handle={editor} plain label={t("Shared draft")} documents={documents}
            together={live.binding} onChange={setContent} />
        </div>
        {tab === "preview" && <div className="room-scroll preview">
          {play ? <>
            <p>{t("Story preview")} · v{version}{dirty || version !== room.version ? " · " + t("Waiting to sync") : ""}</p>
            {player(story ? 0 : link!.block, target.startsWith("scene:") ? link?.id : "")}
          </> : <RoomFrame value={source => player(blocks.findIndex(b => b.content === source))}>
            <PagePreview path={room.path} turn={0} content={content} pending={{}} />
          </RoomFrame>}
        </div>}
        {tab === "review" && before && <div className="room-scroll">
          <h2>{t("Review draft")}</h2>
          {room.base !== room.current && <p className="notice">{t("The published version changed. Check the entire comparison before replacing it.")}</p>}
          <Lines before={before.text} after={content} />
          {!upToDate ? <button onClick={() => void openReview()}>{t("Refresh comparison")}</button> :
            <form onSubmit={e => {
              e.preventDefault();
              void run(async () => {
                const next = await post<{id: number}>(url, { action: "propose", version: before.version, current: before.current, text: message });
                go("/changes/" + next.id);
              });
            }}>
              <label>{t("Describe the change")}<input required value={message} onChange={e => describe(e.target.value)} /></label>
              <button className="primary" disabled={!ready || before.text === content || !message.trim()}>{t("Send for review")}</button>
            </form>}
        </div>}
        {!room.closed && <LivePointers url={url} editor={editor} version={room.version} enabled={pointers} connected={setConnected} name={me.name} view={tab + target} />}
      </section>
      <aside className="room-chat">
        <div className="room-roster">
          <div><strong>{t("Discussion")}</strong><small>{t("{count} online", { count: room.online.length })}</small></div>
          {room.online.slice().sort((a,b) => a.name.localeCompare(b.name)).map(p => <div className="room-person" key={p.name}>
            <span aria-hidden="true" className="room-avatar" style={{backgroundColor:colorOf(p.name)}}>{Array.from(p.name)[0]?.toUpperCase()}</span>
            <strong>{p.name}</strong>
            <small>{p.typing ? t("Typing…") : p.tab === "source" ? t("Source") : p.tab === "preview" ? p.scene.slice(6) || t("Preview") : t("Review draft")}</small>
            {p.name !== me.name && (p.tab || follow === p.name) && <button aria-pressed={follow === p.name} onClick={() => track(follow === p.name ? "" : p.name)}>
              {follow === p.name ? t("Stop following") : p.scene ? t("Follow scene") : t("Follow")}</button>}
          </div>)}
        </div>
        <div className="room-feed" ref={feed}>
          {!room.messages.length && <p className="quiet">{t("Ask a question or select a passage to discuss.")}</p>}
          {room.messages.map(m => <article key={m.id}>
            <strong>{m.name}</strong> <small>#{m.id} · {when(m.created_at)} · v{m.version}</small>
            {m.target && <button className="pin" disabled={!locate(m.target, content, story)} onClick={() => jump(m.target)}>
              {locate(m.target, content, story) ? m.target.slice(6) : t("Target changed")}</button>}
            <p>{m.text}</p>
            {m.answer && <p className="room-answer"><strong>{t("AI assistant")}</strong><br />{m.answer}</p>}
            {m.outcome && <small>{m.provider} · {outcome(m.outcome)} {m.applied_by}</small>}
            {m.outcome === "applied" && editing && m.version + 1 === room.version &&
              <button disabled={!ready} onClick={() => void act("undo",{message:m.id})}>{t("Undo suggestion")}</button>}
            {(m.outcome === "queued" || m.outcome === "running") && m.name === me.name &&
              <button onClick={() => void act("cancel",{message:m.id})}>{t("Cancel")}</button>}
            {m.suggestion && m.outcome === "ready" && <details>
              <summary>{t("Review suggestion")}</summary>
              {m.version !== room.version ? <button onClick={() => { write(m.text); ask(true); }}>{t("Ask again")}</button> : <>
                <Lines before={content} after={m.suggestion} />
                {editing && <div className="actions">
                  <button className="primary" disabled={!ready} onClick={() => void act("apply", {message:m.id})}>{t("Apply to draft")}</button>
                  <button disabled={busy} onClick={() => void act("decline", {message:m.id})}>{t("Decline")}</button>
                </div>}
              </>}
            </details>}
            {!m.outcome && (author && !room.closed ? <button className="quiet-button" disabled={busy} onClick={() => void act("resolve",{message:m.id,resolved:!m.resolved})}>
              {m.resolved ? t("Reopen") : t("Resolve")}</button> : m.resolved && <small>{t("Resolved")}</small>)}
          </article>)}
        </div>
        {!room.closed && room.role !== "observer" && <form className="room-compose" onSubmit={e => {e.preventDefault();send();}}>
          {target && !ai && <button type="button" className="pin" onClick={() => focus("")}>{target.slice(6)} ×</button>}
          {ai && <label>{t("Model")}<select value={model} onChange={e => choose(e.target.value)}>
            {models.data?.providers.map(p => <option value={p.id} key={p.id}>{p.id} · {p.model}</option>)}</select>
            {models.data?.providers.length === 0 && t("No model is configured.")}</label>}
          <textarea rows={3} required maxLength={4000} placeholder={ai ? t("Ask the assistant") : t("Message the room")}
            aria-label={t("Room message")} value={chat} onChange={e => { typing.current = !ai && e.target.value ? Date.now() + 2400 : 0; write(e.target.value); }} onBlur={() => { typing.current = 0; }} />
          <div className="actions">
            {editing && tab === "source" && !ai && <button type="button" onClick={() => {
              const view = editor.current?.view;
              const selection = view?.state.selection.main;
              if (view && selection && !selection.empty) { setAiError(""); focus("quote:" + view.state.sliceDoc(selection.from,selection.to).slice(0,220)); }
              else setAiError(t("Select text in the draft first."));
            }}>{t("Pin selection")}</button>}
            {editing && me.features.chat && <button type="button" aria-pressed={ai} onClick={() => ask(!ai)}>{t("AI assistant")}</button>}
            <button className="primary" disabled={!chat.trim() || busy || (ai && (!model || !ready))}>{ai ? t("Ask the assistant") : t("Send")}</button>
          </div>
        </form>}
      </aside>
    </div>
  </main>;
}

function outcome(value: string) {
  switch (value) {
    case "queued": return t("Queued");
    case "running": return t("Thinking…");
    case "ready": return t("Answered");
    case "cancelled": return t("Cancelled");
    case "applied": return t("Applied");
    case "undone": return t("Undone");
    case "declined": return t("Declined");
    default: return t("Request failed");
  }
}
