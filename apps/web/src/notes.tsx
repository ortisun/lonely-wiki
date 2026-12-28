import "./notes.css";
import { useEffect, useRef, useState } from "react";

import { flushSync } from "react-dom";
import { type Me, post, query } from "./api.ts";
import { Picker } from "./controls.tsx";
import { useAction, useApi, useSettled, useTitle } from "./hooks.ts";
import { blocks, insertBlock } from "./note-text.ts";
import { Icon } from "./icons.tsx";
import { go, setUnsaved } from "./router.tsx";
import { Field, Form, useIssue } from "./validation.tsx";
import { locale, t } from "./words.ts";

interface Note {
  id: number;
  mine: boolean;
  author: string;
  updated: number;
  topic: string;
  title: string;
  body: string;
  pinned: boolean;
  version: number;
  audience: "private" | "shared" | "public";
  readers: string[];
}
const address = (id: number) => "/notes/" + id;
const stamp = (note: Note) => new Date(note.updated).toLocaleDateString(locale, { day: "numeric", month: "short", year: "numeric" });
const heading = (me: Me) => me.visitor ? t("Public notes") : t("My notes");

function Audience({ value }: { value: Note["audience"] }) {
  return <span className="note-audience" data-access={value}>
    <Icon name={value === "private" ? "lock" : value === "shared" ? "person" : "eye"} size={14} />
    {value === "private" ? t("Private") : value === "shared" ? t("Shared") : t("Public")}
  </span>;
}

function Failure({ message }: { message: string }) {
  return <p role="alert" className="problem note-failure"><Icon name="alert" />{message}</p>;
}

export function NotesScreen({ me, route }: { me: Me; route: string }) {
  useTitle(heading(me));
  return <main className="screen wide-screen notes">
    {!route ? <Shelf me={me} /> : <>
      <a href="/notes" className="notes-back"><Icon name="previous" />{heading(me)}</a>
      {route === "new" && !me.visitor ? <Write /> : /^\d+$/.test(route) ? <Opened id={Number(route)} visitor={me.visitor} />
        : <Failure message={t("This note is unavailable.")} />}
    </>}
  </main>;
}

function Shelf({ me }: { me: Me }) {
  const [scope, select] = useState(me.visitor ? "public" : "mine");
  const [words, search] = useState("");
  const [topic, filter] = useState("");
  const term = useSettled(words.trim(), 200);
  const { data, error, reload } = useApi<Note[]>(term ? query("/notes", { q: term }) : "/notes");
  useEffect(() => {
    addEventListener("focus", reload);
    return () => removeEventListener("focus", reload);
  }, [reload]);
  const all = data ?? [];
  const selected = all.filter(n => scope === "mine" ? n.mine : scope === "shared" ? !n.mine && n.audience === "shared" : n.audience === "public");
  const topics = [...new Set(selected.map(n => n.topic).filter(Boolean))].sort((a, b) => a.localeCompare(b, locale));
  const shown = selected.filter(n => !topic || n.topic === topic);
  const tabs = [{ value: "mine", label: t("My notes") }, { value: "shared", label: t("Shared with me") }, { value: "public", label: t("Public notes") }];
  return <>
    <div className="notes-heading">
      <div><h1>{heading(me)}</h1><p>{me.visitor ? t("Notes published for everyone who can read this wiki.") : t("New notes are private until you share them.")}</p></div>
      {me.visitor ? <a className="button" href="/sign-in?notes=/notes">{t("Sign in")}</a> : <a className="button primary" href="/notes/new"><Icon name="plus" />{t("New note")}</a>}
    </div>
    {!me.visitor && <div className="note-tabs" role="group" aria-label={t("Note collections")}>
      {tabs.map(tab => <button key={tab.value} aria-pressed={scope === tab.value} onClick={() => { select(tab.value); filter(""); }}>{tab.label}</button>)}
    </div>}
    <div className="notes-filter">
      <label><Icon name="search" /><input type="search" aria-label={t("Search notes")} placeholder={t("Search notes")} value={words}
        onChange={event => { search(event.target.value); filter(""); }} /></label>
      <Picker label={t("Topic")} value={topic} onChange={filter} options={[{ value: "", label: t("All topics"), icon: "folder" }, ...topics.map(value => ({ value, label: value }))]} />
    </div>
    {error ? <Failure message={error.message} /> : !data ? <p role="status">{t("Loading notes…")}</p> : shown.length ?
      <div className="notes-grid">{shown.map(n => <a className="note-paper" key={n.id} href={address(n.id)}>
        <div><span className="note-topic">{n.pinned && <Icon name="star" />}{n.topic || t("Unfiled")}</span><Audience value={n.audience} /></div>
        <h2>{n.title}</h2><p>{blocks(n.body).map(line => line.text).join(" ")}</p>
        <footer><span>{n.author}</span><time>{stamp(n)}</time></footer>
      </a>)}</div> :
      <section className="notes-empty">
        <div className="notes-art"><Icon name="note" size={39} /></div>
        <h2>{term || topic ? t("No matching notes") : scope === "mine" ? t("A place for your ideas") : scope === "shared" ? t("No one has shared a note with you yet.") : t("No public notes yet.")}</h2>
        {term || topic ? <button onClick={() => { search(""); filter(""); }}>{t("Clear filters")}</button> : scope === "mine" &&
          <><p>{t("Collect meeting notes, snippets and plans. Give them a topic to find them later.")}</p>
            <a className="button" href="/notes/new">{t("Write your first note")}<Icon name="next" /></a></>}
      </section>}
  </>;
}

function Opened({ id, visitor }: { id: number; visitor: boolean }) {
  const { data, error, reload } = useApi<Note>(address(id));
  const [mode, change] = useState<"read" | "edit" | "access" | "delete">("read");
  const [copied, copy] = useState(false);
  const action = useAction();
  useEffect(() => {
    if (mode !== "read") return;
    addEventListener("focus", reload);
    return () => removeEventListener("focus", reload);
  }, [mode, reload]);
  if (error) return <><Failure message={t("This note is unavailable.")} />
    {visitor && <a className="button" href={query("/sign-in", { notes: address(id) })}>{t("Sign in")}</a>}</>;
  if (!data) return <p role="status">{t("Loading notes…")}</p>;
  const done = () => { change("read"); reload(); };
  if (mode === "edit" && data.mine) return <Write note={data} done={done} />;
  return <article className="note-sheet">
    <div className="notes-heading">
      <Audience value={data.audience} />
      <div className="actions">
        {data.audience !== "private" && <button onClick={() => void action.run(async () => {
          await navigator.clipboard.writeText(location.origin + address(id)); copy(true);
        })}><Icon name={copied ? "check" : "link"} />{copied ? t("Copied") : t("Copy link")}</button>}
        {data.mine && mode === "read" && <>
          <button onClick={() => change("access")}><Icon name="person" />{t("Share")}</button>
          <button className="primary" onClick={() => change("edit")}><Icon name="edit" />{t("Edit")}</button>
          <button aria-label={t("Delete note")} onClick={() => change("delete")}><Icon name="trash" /></button>
        </>}
      </div>
    </div>
    {data.mine && mode === "access" && <Access note={data} done={done} />}
    {data.mine && mode === "delete" && <div role="group" className="notes-prompt" aria-labelledby="delete-note-heading">
      <h2 id="delete-note-heading">{t("Permanently delete this note?")}</h2>
      <div className="actions"><button autoFocus onClick={done} disabled={action.busy}>{t("Cancel")}</button>
        <button className="danger" disabled={action.busy} onClick={() => void action.run(async () => {
          await post(address(id) + "/delete", { version: data.version }); go("/notes", { replace: true });
        })}>{t("Delete note")}</button></div>
    </div>}
    {action.error && <Failure message={action.error} />}
    <h1>{data.title}</h1>
    <p className="note-meta">{data.pinned && <Icon name="star" />}{data.topic && <strong>{data.topic}</strong>} {data.author} · {stamp(data)}</p>
    <div className="note-text" dir="auto">{blocks(data.body).map(({ kind, text }, i) => {
      if (kind === "code") return <pre key={i}><code>{text}</code></pre>;
      if (kind === "heading") return <h2 key={i}>{text}</h2>;
      return <div key={i} className={"note-line " + kind}>
        {kind === "bullet" && <span aria-hidden="true">• </span>}
        {(kind === "task" || kind === "done") && <input type="checkbox" aria-label={text} checked={kind === "done"} disabled />}
        {text}
      </div>;
    })}</div>
  </article>;
}

function Access({ note, done }: { note: Note; done: () => void }) {
  const [saved] = useState(note);
  const [choice, choose] = useState<string>(note.audience);
  const [names, setNames] = useState(note.readers);
  const [search, setSearch] = useState("");
  const people = useApi<string[]>("/people");
  const action = useAction();
  const available = (people.data ?? []).filter(name => name !== note.author && name.toLowerCase().includes(search.trim().toLowerCase()));
  return <section className="notes-prompt" aria-labelledby="note-access">
    <h2 id="note-access">{t("Who can read this note?")}</h2>
    <Picker label={t("Visibility")} value={choice} onChange={choose} options={[
      { value: "private", label: t("Only me"), icon: "lock" },
      { value: "shared", label: t("Selected people"), icon: "person" },
      { value: "public", label: t("Everyone who can read this wiki"), icon: "eye" },
    ]} />
    {choice === "shared" && <>
      <input type="search" placeholder={t("Find a person")} aria-label={t("Find a person")} value={search} onChange={e => setSearch(e.target.value)} />
      <div className="note-people">
        {people.error ? <Failure message={people.error.message} /> : people.data && !available.length ? <p>{t("No matching people")}</p> : available.map(name =>
          <label key={name}><input type="checkbox" checked={names.includes(name)} onChange={e => setNames(e.target.checked ? [...names, name] : names.filter(n => n !== name))} />{name}</label>)}
      </div>
      <p>{names.length ? names.join(", ") : t("Choose at least one reader.")}</p>
    </>}
    <p>{choice === "public" ? t("Visitors can read this note if anonymous reading is enabled. Only you can edit it.")
      : choice === "shared" ? t("Readers can see the topic and all future edits. Only you can make changes.") : t("Saving removes access for everyone else.")}</p>
    {action.error && <Failure message={action.error} />}
    <div className="actions">
      <button autoFocus disabled={action.busy} onClick={done}>{t("Cancel")}</button>
      <button className="primary" disabled={action.busy || (choice === "shared" && !names.length)} onClick={() => void action.run(async () => {
        await post(address(note.id) + "/access", { version: saved.version, audience: choice, readers: choice === "shared" ? names : [] }); done();
      })}>{choice === "public" ? t("Make public") : t("Save access")}</button>
    </div>
  </section>;
}

function NoteText({ text, set }: { text: string; set: (text: string) => void }) {
  const { input, issue } = useIssue({ value: text, required: true, maxLength: 100000 });
  const area = useRef<HTMLTextAreaElement>(null);
  const tools = [
    ["heading", t("Heading 2"), "## "], ["bullets", t("Bullet list"), "- "],
    ["task", t("Task list"), "- [ ] "], ["code", t("Code"), "```\n"],
  ] as const;
  return <><div className="note-toolbar">{tools.map(([icon, label, prefix]) =>
    <button type="button" key={icon} aria-label={label} title={label} onClick={() => {
      const el = area.current;
      if (!el) return;
      const { value, caret } = insertBlock(text, el.selectionStart, el.selectionEnd, prefix);
      flushSync(() => set(value));
      el.focus();
      el.setSelectionRange(caret, caret);
    }}><Icon name={icon} size={18} /></button>)}</div>
    <textarea ref={area} aria-label={t("Note text")} placeholder={t("Start writing…")} value={text} required maxLength={100000} rows={14}
    dir="auto" {...input} onChange={e => set(e.target.value)} />{issue}</>;
}

function Write({ note: current, done }: { note?: Note; done?: () => void }) {
  const [note] = useState(current);
  const [discard, confirmDiscard] = useState(false);
  const [title, setTitle] = useState(note?.title ?? "");
  const [topic, setTopic] = useState(note?.topic ?? "");
  const [body, setBody] = useState(note?.body ?? "");
  const [pinned, pin] = useState(note?.pinned ?? false);
  const prefs = useApi<Note[]>("/notes");
  const topics = [...new Set(prefs.data?.filter(n => n.mine && n.topic && n.topic !== topic).map(n => n.topic))];
  const dirty = title !== (note?.title ?? "") || body !== (note?.body ?? "") || topic !== (note?.topic ?? "") || pinned !== (note?.pinned ?? false);
  const form = useRef<HTMLFormElement>(null);
  const action = useAction();
  useEffect(() => { setUnsaved(dirty); return () => setUnsaved(false); }, [dirty]);
  return <Form ref={form} className="note-sheet note-write" onKeyDown={event => {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s") {
      event.preventDefault(); form.current?.requestSubmit();
    }
  }} onSubmit={event => {
    event.preventDefault();
    void action.run(async () => {
      const result = await post<{ id: number }>("/notes", { id: note?.id, version: note?.version, title, body, topic, pinned });
      setUnsaved(false);
      if (done) done(); else go(address(result.id), { replace: true });
    });
  }}>
    <div className="notes-heading"><Audience value={note?.audience ?? "private"} />
      <div className="actions">
        <button type="button" aria-pressed={pinned} onClick={() => pin(!pinned)}><Icon name="star" />{pinned ? t("Pinned") : t("Pin")}</button>
        <button type="button" disabled={action.busy} onClick={() => done ? dirty ? confirmDiscard(true) : done() : go("/notes")}>{t("Cancel")}</button>
        <button className="primary" disabled={action.busy} type="submit"><Icon name="check" />{t("Save note")}</button>
      </div>
    </div>
    {discard && <div className="notes-prompt" role="group" aria-labelledby="discard-note-heading">
      <h2 id="discard-note-heading">{t("Leave without saving what you wrote?")}</h2>
      <div className="actions">
        <button autoFocus type="button" onClick={() => confirmDiscard(false)}>{t("Keep editing")}</button>
        <button type="button" className="danger" onClick={done}>{t("Leave without saving")}</button>
      </div>
    </div>}
    {note && note.audience !== "private" && <p>{t("Everyone with access will see your changes.")}</p>}
    {action.error && <Failure message={action.error} />}
    <Field className="note-title" autoFocus aria-label={t("Note title")} placeholder={t("Note title")} value={title} onChange={e => setTitle(e.target.value)} required maxLength={180} />
    <div className="note-topic-field"><Icon name="folder" /><Field aria-label={t("Topic")} placeholder={t("Add a topic")} value={topic} onChange={e => setTopic(e.target.value)} maxLength={80} /></div>
    {topics.length > 0 && <div className="note-hints">{topics.filter(item => item.toLowerCase().includes(topic.toLowerCase())).slice(0, 8).map(item =>
      <button type="button" key={item} onClick={() => setTopic(item)}>{item}</button>)}</div>}
    <NoteText text={body} set={setBody} />
  </Form>;
}
