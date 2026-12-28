import "./assistant.css";
import { kindOf } from "@wiki-pp/core/kinds";
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

import { type DocumentEntry, type Edit, type EditReport, get, post, remove, submit } from "./api.ts";
import { Compare } from "./compare.tsx";
import { Picker } from "./controls.tsx";
import { useAction, useApi, when } from "./hooks.ts";
import { Icon } from "./icons.tsx";
import { MoveDialog } from "./move.tsx";
import { go, pageUrl } from "./router.tsx";
import { language, plural, t } from "./words.ts";

type Draft = Edit & { before?: string; report: EditReport };
interface Turn { prompt: string; answer: string; sources: string[]; edits: Draft[] }
interface Chat { id: number; scope: string; provider: string; turns: Turn[] }
interface Index {
  providers: { id: string; model: string }[];
  chats: { id: number; subject: string; provider: string; updated_at: string }[];
}
const providers: Record<string, string> = { ollama: "Ollama", openai: "OpenAI", claude: "Claude", gemini: "Gemini" };

interface Props { current?: DocumentEntry; onChanged: () => void }

export function Assistant({ current, onChanged }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  const end = useRef<HTMLDivElement>(null);
  const [opened, setOpened] = useState(false);
  const { data, error: loadingError, reload } = useApi<Index>(opened ? "/assistant" : null);
  const { busy, error, run, clear } = useAction();
  const [history, showHistory] = useState(false);
  const [chat, setChat] = useState<Chat | null>(null);
  const [scope, setScope] = useState("");
  const [choice, choose] = useState("");
  const [task, setTask] = useState("auto");
  const [message, setMessage] = useState("");
  const [sending, setSending] = useState("");
  const [preview, setPreview] = useState<Turn | null>(null);
  const [deleting, setDeleting] = useState<number | null>(null);
  const page = current && current.kind !== "file" && current.kind !== "image" ? current : null;
  const provider = chat?.provider ?? (choice || data?.providers[0]?.id || "");
  const selected = data?.providers.find((p) => p.id === provider);
  const turns = chat?.turns ?? [];
  const full = turns.length >= 24;
  const fresh = () => {
    setScope(page?.path ?? "");
    setChat(null);
    setTask("auto");
    setMessage("");
    showHistory(false);
    clear();
    requestAnimationFrame(() => input.current?.focus());
  };
  const navigate = () => { dialog.current?.close(); };
  const send = () => {
    if (!message.trim() || !selected || busy || full) return;
    void run(async () => {
      setSending(message.trim());
      try {
        const answer = await post<Chat>("/assistant", { id: chat?.id, seen: turns.length, language, provider, scope, task, prompt: message.trim() });
        setChat(answer);
        setTask("auto");
        setMessage("");
        reload();
      } finally {
        setSending("");
        requestAnimationFrame(() => input.current?.focus());
      }
    });
  };
  useEffect(() => {
    if (!history) end.current?.scrollIntoView({ block: "end" });
  }, [chat, history, sending, error]);
  const historyTitle = t("Conversation history");
  const newTitle = t("New conversation");
  const name = t("AI assistant");
  const starters = [
    { task: "page", icon: "note", title: t("Draft a page"), text: t("Create a page about ") },
    { task: "edit", icon: "edit", title: t("Edit this page"), text: t("Revise this page to ") },
    { task: "diagram", icon: "graph", title: t("Draw a diagram"), text: t("Create a Mermaid diagram showing ") },
    { task: "organize", icon: "move", title: t("Organize pages"), text: t("Suggest a folder structure and prepare moves for related pages. Preserve their contents.") },
  ] as const;
  return <>
    <button type="button" className="assistant-open" aria-label={name} aria-controls="wiki-assistant" aria-haspopup="dialog" onClick={() => {
      if (!chat && !message) setScope(page?.path ?? "");
      if (opened) reload();
      setOpened(true);
      dialog.current?.showModal();
      requestAnimationFrame(() => input.current?.focus());
    }}><Icon name="spark" size={25} /><span aria-hidden="true">{name}</span></button>
    {createPortal(<dialog id="wiki-assistant" className="assistant" ref={dialog} aria-label={name}
      onClick={(event) => { if (event.target === dialog.current && event.clientX < dialog.current.getBoundingClientRect().left) dialog.current.close(); }}
      onKeyDown={(event) => { if (event.key === "Escape") event.stopPropagation(); }}>
      <header>
        <Icon name="assistant" size={21} /><h2>{history ? historyTitle : name}</h2>
        <button className="icon-button" aria-label={newTitle} title={newTitle} disabled={busy} onClick={fresh}><Icon name="plus" /></button>
        <button className="icon-button" aria-label={historyTitle} title={historyTitle} aria-pressed={history} disabled={busy}
          onClick={() => { if (!history) reload(); showHistory(!history); setDeleting(null); clear(); }}><Icon name="history" /></button>
        <button className="icon-button" aria-label={t("Close")} onClick={() => dialog.current?.close()}><Icon name="close" /></button>
      </header>
      {loadingError && <div className="notice" role="alert">{loadingError.message} <button onClick={reload}>{t("Try again")}</button></div>}
      {!data && !loadingError && <p className="assistant-info" role="status">{t("Loading conversations…")}</p>}
      {data && history && <div className="assistant-log">
        {data.chats.length === 0 && <p className="quiet">{t("Your conversations will appear here.")}</p>}
        {data.chats.map((item) => <div className="assistant-past" key={item.id}>
          <button className="quiet-button" disabled={busy} onClick={() => void run(async () => {
            const opened = await get<Chat>("/assistant/" + item.id);
            setChat(opened); setTask("auto"); setScope(opened.scope); showHistory(false); setMessage("");
          })}>{item.subject}<small>{providers[item.provider] ?? item.provider} · {when(item.updated_at)}</small></button>
          {deleting === item.id ? <>
            <button className="danger" disabled={busy} onClick={() => void run(async () => {
              await remove("/assistant/" + item.id);
              if (chat?.id === item.id) { setChat(null); setMessage(""); setTask("auto"); setScope(page?.path ?? ""); }
              setDeleting(null); reload();
            })}>{t("Delete")}</button>
            <button autoFocus className="icon-button" aria-label={t("Cancel")} onClick={() => setDeleting(null)}><Icon name="close" /></button>
          </> : <button className="icon-button" aria-label={t("Delete {title}?", {title:item.subject})} onClick={() => setDeleting(item.id)}><Icon name="trash" /></button>}
        </div>)}
      </div>}
      {data && !history && <>
        <div className="assistant-options">
          <Picker label={t("Context")} portal={dialog.current} value={scope} disabled={!!chat || busy}
            onChange={(value) => { setTask("auto"); setScope(value); }}
            options={[
              { value: "", label: t("Whole wiki"), icon: "graph" },
              ...(page ? [{ value: page.path, label: page.title, icon: "file" as const, detail: page.path }] : []),
              ...(scope && scope !== page?.path ? [{ value: scope, label: scope }] : []),
            ]} />
          <Picker label={t("Model")} portal={dialog.current} value={provider} disabled={!!chat || busy || !data.providers.length}
            onChange={choose} options={[
              ...(!selected ? [{ value: provider, label: t("Unavailable") }] : []),
              ...data.providers.map((p) => ({ value: p.id, label: providers[p.id] + " · " + p.model, icon: "assistant" as const })),
            ]} />
        </div>
        <div className="assistant-log" role="log" aria-label={t("Messages")}>
          {!selected && <div className="assistant-info">
            <h3>{t("Connect a model")}</h3>
            <p>{t("Ask the wiki administrator to enable Ollama, OpenAI, Claude or Gemini on the server.")}</p>
            <p>{t("Choose a model in Administration → Features and AI.")}</p>
          </div>}
          {selected && !turns.length && !sending && <div className="assistant-start">
            <h3>{t("What would you like to work on?")}</h3>
            <p className="quiet">{scope ? t("Ask about this document or prepare a draft. You review every change.") : t("Find related pages, connect ideas or plan a reorganization. You review every change.")}</p>
            {starters.filter((item) => item.task !== "edit" || (scope && kindOf(scope) === "page")).map((item) => <button key={item.icon} onClick={() => {
              if (item.icon === "move") setScope("");
              setTask(item.task); setMessage(item.text); input.current?.focus();
            }}><Icon name={item.icon} size={18} />{item.title}<Icon name="chevron" /></button>)}
          </div>}
          {turns.map((turn, index) => <div className="assistant-turn" key={index}>
            <p className="assistant-user">{turn.prompt}</p>
            <p className="assistant-author"><Icon name="assistant" />{providers[provider] ?? provider}{turn.edits.length > 0 && <span className="quiet"> · {t("Draft")}</span>}</p>
            <p className="assistant-answer">{turn.answer}</p>
            {!!turn.sources.length && <details>
              <summary>{plural(turn.sources.length, "{count} document consulted", "{count} documents consulted")}</summary>
              {turn.sources.map((path) => <a href={pageUrl(path)} key={path} onClick={navigate}>{path}</a>)}
            </details>}
            {!!turn.edits.length && <button className="assistant-review" onClick={() => setPreview(turn)}>
              <Icon name="review" />{plural(turn.edits.length, "Preview {count} change", "Preview {count} changes")}<Icon name="chevron" />
            </button>}
          </div>)}
          {sending && <><p className="assistant-user">{sending}</p><p className="assistant-author" role="status"><Icon name="assistant" />{t("Preparing an answer…")}</p></>}
          <div ref={end} />
        </div>
      </>}
      {error && <div className="assistant-error" role="alert">{error}</div>}
      {data && !history && <footer>
        {full ? <button onClick={fresh}>{newTitle}</button> : <>
          {task !== "auto" && <button className="assistant-task" disabled={busy} onClick={() => setTask("auto")} title={t("Clear task")}>
            {starters.find((s) => s.task === task)?.title}<Icon name="close" size={14} />
          </button>}
          <form onSubmit={(e) => { e.preventDefault(); send(); }}>
            <textarea ref={input} rows={3} maxLength={4000} value={message} disabled={!selected || busy}
              aria-label={t("Message")} placeholder={t("Ask a question or describe a change…")} onChange={(e) => setMessage(e.target.value)}
              onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); send(); } }} />
            <button className="primary" type="submit" aria-label={t("Send message")} title={t("Send message")} disabled={busy || !message.trim() || !selected}><Icon name="up" size={19} /></button>
          </form>
          {selected && <p className="quiet">{t("Your message and context go to {provider}. History is private.", {provider: providers[provider] ?? provider})}</p>}
        </>}
      </footer>}
      {preview && <Review turn={preview} onClose={() => setPreview(null)} onSent={(id) => {
        setPreview(null); onChanged(); navigate(); go("/changes/" + id);
      }} />}
    </dialog>, document.body)}
  </>;
}

interface ReviewProps { turn: Turn; onClose: () => void; onSent: (id: number) => void }

/** Send only the fields of a wiki edit, never the prompt or the conversation. */
function changes(drafts: Draft[]): Edit[] {
  return drafts.map(({ action, path, content, new_path, base_revision }) => ({ action, path, content, new_path, base_revision }));
}

function Review({ turn, onClose, onSent }: ReviewProps) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [drafts, setDrafts] = useState(turn.edits);
  const [editing, setEditing] = useState(false);
  const { busy, error, run } = useAction();
  useEffect(() => {
    const el = dialog.current;
    el?.showModal();
    return () => el?.close();
  }, []);
  const hasMoves = drafts.some((edit) => edit.new_path !== undefined);
  const blocked = hasMoves || drafts.some((edit) => !edit.report || edit.report.problems.length || edit.report.conflict)
    || drafts.every((edit) => edit.report.does === "nothing");
  const update = (at: number, patch: Partial<Edit>) =>
    setDrafts((items) => items.map((item, i) => i === at ? { ...item, ...patch } : item));
  const check = () => void run(async () => {
    const reports = await post<EditReport[]>("/check", { edits: changes(drafts) });
    setDrafts(drafts.map((draft, i) => ({ ...draft, report: reports[i]! })));
    setEditing(false);
  });
  const propose = () => void run(async () => {
    const result = await submit(t("AI draft · {path}", { path: drafts[0]?.path ?? "" }), changes(drafts), false);
    onSent(result.id);
  });
  if (hasMoves && drafts.every((edit) => edit.new_path !== undefined)) {
    return <MoveDialog proposeOnly initial={drafts.map((edit) => ({
      path: edit.path, new_path: edit.new_path!, base_revision: edit.base_revision!,
    }))} onClose={onClose} onSent={(result) => onSent(result.id)} />;
  }
  return <dialog ref={dialog} className="assistant-preview" aria-label={t("Preview")}
    onCancel={(event) => { if (busy) event.preventDefault(); else onClose(); }}>
    <header><h2>{t("Review the draft")}</h2>
      <button className="icon-button" aria-label={t("Close")} disabled={busy} onClick={onClose}><Icon name="close" /></button>
    </header>
    <div className="assistant-log">
      {hasMoves && <p className="notice">{t("Review moves separately from text edits. Remove one group from this draft to continue.")}</p>}
      {drafts.map((edit, index) => <section key={index}>
        <h3>{edit.new_path !== undefined ? t("Move {from} to {to}", { from: edit.path, to: edit.new_path }) :
          edit.base_revision ? t("Edit {path}", { path: edit.path }) : t("Create {path}", { path: edit.path })}</h3>
        {editing ? <div className="stack">
          {(edit.new_path !== undefined || !edit.base_revision) && <label>{t("New path")}
            <input disabled={busy} value={edit.new_path ?? edit.path} onChange={(e) =>
              update(index, edit.new_path !== undefined ? { new_path: e.target.value } : { path: e.target.value })} />
          </label>}
          {edit.content !== undefined && <label>{t("Draft text")}<textarea rows={12} value={edit.content} disabled={busy}
            onChange={(e) => update(index, { content: e.target.value })} /></label>}
          {drafts.length > 1 && <button disabled={busy} onClick={() => setDrafts(drafts.filter((_, i) => i !== index))}>{t("Remove from draft")}</button>}
        </div> : <>
          {edit.report?.problems.map((p) => <p className="problem" key={p}>{p}</p>)}
          {edit.report?.warnings.map((p) => <p className="notice" key={p}>{p}</p>)}
          {edit.content !== undefined && <Compare kind={kindOf(edit.path) ?? "page"} title={edit.path} path={edit.path} before={edit.before ?? null} after={edit.content} />}
        </>}
      </section>)}
    </div>
    <footer>
      {error && <p className="problem" role="alert">{error}</p>}
      <p className="quiet">{t("The wiki will publish only after approval.")}</p>
      <button disabled={busy} onClick={onClose}>{t("Cancel")}</button>
      {editing ? <button className="primary" disabled={busy} onClick={check}>{t("Check and preview")}</button> : <>
        <button disabled={busy} onClick={() => setEditing(true)}><Icon name="edit" />{t("Edit")}</button>
        <button className="primary" disabled={busy || blocked} onClick={propose}>{t("Send for review")}</button>
      </>}
    </footer>
  </dialog>;
}
