import "./study.css";
import { createContext, type ReactNode, useContext, useEffect, useRef, useState } from "react";
import { type DocumentEntry, post } from "./api.ts";
import { Picker } from "./controls.tsx";
import { useAction, useApi, useTitle } from "./hooks.ts";
import { Icon } from "./icons.tsx";
import { go, pageUrl } from "./router.tsx";
import { Field, Form, useIssue } from "./validation.tsx";
import { locale, plural, t } from "./words.ts";

interface Note {
  id: number;
  version: number;
  document: number | null;
  path: string | null;
  source: string | null;
  kind: string;
  title: string;
  body: string;
  question: string;
  links: number[];
  due: number | null;
  minutes: number[];
  reviews: number;
}
interface Collection { notes: Note[]; now: number }
interface Draft { note?: Note; path?: string; body?: string; link?: number }

const types = () => [
  { value: "fleeting", label: t("Fleeting note"), detail: t("Capture a thought to develop later.") },
  { value: "literature", label: t("Literature note"), detail: t("Summarize a source in your own words.") },
  { value: "permanent", label: t("Permanent note"), detail: t("Write one lasting idea and link it to others.") },
];
const typeName = (note: Note) => types().find(item => item.value === note.kind)?.label;
const address = (id: number) => "/study/" + id;
const plain = (s: string) => s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase().trim();
const date = (ms: number) => new Date(ms).toLocaleString(locale, { dateStyle: "medium", timeStyle: "short" });
const interval = (minutes: number) => minutes < 60 ? t("{count} min", { count: minutes })
  : minutes < 1440 ? t("{count} h", { count: minutes / 60 }) : plural(minutes / 1440, "{count} day", "{count} days");

const Editor = createContext<(draft: Draft) => void>(() => {});
export const useStudy = () => useContext(Editor);

/** The same editor is available while reading, in the notebook and in the collection. */
export function StudyTools({ documents, children }: { documents: DocumentEntry[]; children: ReactNode }) {
  const [draft, open] = useState<Draft | null>(null);
  const [saved, announce] = useState<number | null>(null);
  useEffect(() => {
    if (saved === null) return;
    const timer = setTimeout(() => announce(null), 8000);
    return () => clearTimeout(timer);
  }, [saved]);
  return <Editor value={item => { announce(null); open(item); }}>
    {children}
    {draft && <StudyEditor draft={draft} documents={documents} close={() => open(null)} saved={id => {
      open(null);
      if (location.pathname.split("/")[1] === "study") {
        window.dispatchEvent(new Event("study-changed"));
        go(address(id));
      } else announce(id);
    }} />}
    {saved !== null && <div role="status" className="study-saved"><Icon name="check" />{t("Study note saved.")}
      <a href={address(saved)} onClick={() => announce(null)}>{t("Open note")}</a>
      <button className="icon-button" aria-label={t("Close")} onClick={() => announce(null)}><Icon name="close" /></button>
    </div>}
  </Editor>;
}

function Idea({ body, change }: { body: string; change: (text: string) => void }) {
  const { input, issue } = useIssue({ value: body, required: true });
  return <div><label>{t("Idea / answer")}<textarea {...input} required rows={4} maxLength={20000} value={body}
    placeholder={t("Explain one idea in your own words.")} onChange={e => change(e.target.value)} /></label>{issue}</div>;
}

function StudyEditor({ draft, documents, close, saved }: {
  draft: Draft; documents: DocumentEntry[]; close: () => void; saved: (id: number) => void;
}) {
  const { note } = draft;
  const { data, error } = useApi<Collection>("/study");
  const { busy, error: failure, run } = useAction();
  const [portal, setPortal] = useState<HTMLDialogElement | null>(null);
  const [title, setTitle] = useState(note?.title ?? "");
  const [kind, setKind] = useState(note?.kind ?? (draft.path ? "literature" : "permanent"));
  const [body, setBody] = useState(note?.body ?? draft.body ?? "");
  const [question, setQuestion] = useState(note?.question ?? "");
  const [links, setLinks] = useState(note?.links ?? (draft.link ? [draft.link] : []));
  const [source, setSource] = useState<string | undefined>();
  const doc = source ?? String(note?.document ?? documents.find(item => item.path === draft.path)?.id ?? "");
  const choices = data?.notes.filter(item => item.id !== note?.id && !links.includes(item.id)) ?? [];
  useEffect(() => {
    if (!portal) return;
    portal.showModal();
    portal.querySelector("input")?.focus();
    return () => portal.close();
  }, [portal]);
  return <dialog ref={setPortal} className="study-editor" aria-labelledby="study-editor-heading"
    onCancel={event => { event.preventDefault(); if (!busy) close(); }}>
    <Form className="stack" onSubmit={event => {
      event.preventDefault();
      void run(async () => {
        const result = await post<{ id: number }>("/study", {
          id: note?.id, version: note?.version, document: doc ? Number(doc) : null,
          kind, title, body, question, links,
        });
        saved(result.id);
      });
    }}>
      <header><span className="study-kicker">Zettelkasten</span>
        <h2 id="study-editor-heading">{note ? t("Edit study note") : t("New study note")}</h2></header>
      <Field label={t("Title")} required maxLength={180} value={title} onChange={e => setTitle(e.target.value)} />
      <div className="row">
        <Picker portal={portal} label={t("Note type")} options={types()} value={kind} onChange={setKind} />
        <Picker portal={portal} label={t("Source document")} value={doc} onChange={setSource}
          options={[{ value: "", label: t("No source") }, ...documents.map(item => ({ value: String(item.id), label: item.title, detail: item.path }))]} />
      </div>
      <Idea body={body} change={setBody} />
      <div className="study-connect">
        {choices.length > 0 && <Picker portal={portal} label={t("Link another idea")} value="" disabled={links.length >= 100}
          options={[{ value: "", label: t("Choose a note") }, ...choices.map(item => ({ value: String(item.id), label: item.title, detail: "#" + item.id }))]}
          onChange={value => { if (value) setLinks([...links, Number(value)]); }} />}
        {links.length > 0 && <div className="study-tags">{links.map(id => {
          const label = data?.notes.find(item => item.id === id)?.title ?? "#" + id;
          return <button type="button" key={id} aria-label={t("Unlink {note}", { note: label })} onClick={() => setLinks(links.filter(link => link !== id))}>
            <Icon name="link" />{label}<Icon name="close" size={12} /></button>;
        })}</div>}
      </div>
      <div className="study-prompt">
        <Field label={t("Review question (optional)")} maxLength={1000} value={question} onChange={e => setQuestion(e.target.value)}
          placeholder={t("What do you want to remember?")} />
        <small>{note?.question ? t("Changing the question or answer restarts this card. Clear the question to stop reviews.")
          : t("Add a question to practice this idea with spaced repetition.")}</small>
      </div>
      {error || failure ? <p className="problem" role="alert">{error?.message || failure}</p> : null}
      {draft.path && !doc && source === undefined && <p className="problem" role="alert">{t("The source document is unavailable.")}</p>}
      <div className="actions">
        <button type="submit" className="primary" disabled={busy || !data || (!!draft.path && !doc && source === undefined)}>{t("Save the note")}</button>
        <button type="button" disabled={busy} onClick={close}>{t("Cancel")}</button>
      </div>
    </Form>
  </dialog>;
}

export function StudyScreen({ id }: { id: number }) {
  useTitle(t("Study"));
  const edit = useStudy();
  const { data, error, reload } = useApi<Collection>("/study");
  const [find, search] = useState("");
  const [filter, choose] = useState("");
  const [session, start] = useState<Note[] | null>(null);
  const [focusSlip, setFocusSlip] = useState(false);
  useEffect(() => {
    if (!focusSlip) return;
    document.querySelector<HTMLElement>(".study-slip h2")?.focus();
    setFocusSlip(false);
  }, [focusSlip, id]);
  useEffect(() => {
    const refresh = () => { search(""); choose(""); reload(); };
    window.addEventListener("study-changed", refresh);
    window.addEventListener("focus", reload);
    return () => {
      window.removeEventListener("study-changed", refresh);
      window.removeEventListener("focus", reload);
    };
  }, [reload]);
  const notes = data?.notes ?? [];
  const now = data?.now ?? 0;
  const cards = notes.filter(note => note.due !== null).sort((a, b) => a.due! - b.due!);
  const due = cards.filter(note => note.due! <= now);
  const next = cards[due.length]?.due;
  useEffect(() => {
    if (!next) return;
    const timer = setTimeout(reload, Math.min(86400000, next - now + 250));
    return () => clearTimeout(timer);
  }, [next, now, reload]);
  const shown = notes.filter(note => (!filter || note.kind === filter) &&
    plain([note.title, note.body, note.question, note.source, "#" + note.id].join(" ")).includes(plain(find)));
  const current = shown.find(note => note.id === id) ?? shown[0];
  if (session) return <Practice queue={session} latest={notes} finish={() => { start(null); reload(); }} />;
  return <main className="screen wide-screen study">
    <header className="study-heading">
      <div><h1>{t("Study")}</h1><p className="quiet">{t("Private notes and spaced repetition")}</p></div>
      <button className="primary" onClick={() => edit({})}><Icon name="plus" />{t("New study note")}</button>
    </header>
    {error && <p role="alert" className="problem">{error.message} <button onClick={reload}>{t("Retry")}</button></p>}
    {data && <>
      <section className="study-summary" aria-label={t("Spaced repetition")}>
        <div className="study-count"><strong>{due.length}</strong><span>{t("Due now")}</span></div>
        <div className="study-schedule"><strong>{t("Spaced repetition")}</strong>
          <span>{cards.length ? plural(cards.length, "{count} card", "{count} cards") : t("Write a question on a note to make a review card.")}
            {next && " · " + t("Next review on {date}", { date: date(next) })}</span></div>
        {due.length > 0 && <button onClick={() => start(due)}><Icon name="study" />{t("Start review")}</button>}
      </section>
      <div className="study-heading"><h2>Zettelkasten</h2><span className="quiet">{notes.length ? plural(notes.length, "{count} note", "{count} notes") : t("No notes yet")}</span></div>
      {notes.length === 0 ? <section className="study-empty">
        <Icon name="graph" size={40} />
        <h3>{t("One idea per note")}</h3>
        <p>{t("Capture a thought or select a passage on a page. Rewrite it in your own words and connect it to another idea.")}</p>
        <a href="/highlights"><Icon name="highlight" /> {t("Open the notebook")}</a>
      </section> : <>
        <div className="study-filters">
          <input type="search" value={find} onChange={event => search(event.target.value)} placeholder={t("Find an idea or source")} aria-label={t("Find an idea or source")} />
          <div className="segmented" role="group" aria-label={t("Note type")}>
            {[{ value: "", label: t("All notes") }, ...types()].map(type => <button key={type.value}
              aria-pressed={filter === type.value} onClick={() => choose(type.value)}>{type.label}</button>)}
          </div>
        </div>
        {current ? <div className="study-workspace">
          <nav aria-label={t("Study notes")} className="study-index">
            {shown.map(item => <a key={item.id} href={address(item.id)} onClick={() => setFocusSlip(true)} aria-current={current.id === item.id ? "page" : undefined}>
              <small>#{item.id} · {typeName(item)}</small><strong>{item.title}</strong>
              {item.due !== null && <span><Icon name="calendar" size={13} />{item.due <= now ? t("Due now") : date(item.due)}</span>}
            </a>)}
          </nav>
          <Slip key={current.id} note={current} notes={notes} reload={reload} follow={() => { search(""); choose(""); setFocusSlip(true); }} />
        </div> : <p role="status">{t("No matching notes.")}</p>}
      </>}
    </>}
  </main>;
}

function Slip({ note, notes, reload, follow }: { note: Note; notes: Note[]; reload: () => void; follow: () => void }) {
  const edit = useStudy();
  const [confirm, ask] = useState(false);
  const { busy, run, error } = useAction();
  const links = (label: string, related: Note[]) => related.length > 0 && <section>
    <h3>{label}</h3><div className="study-tags">{related.map(other => <a key={other.id} href={address(other.id)} onClick={follow}>
      <Icon name="link" />{other.title}</a>)}</div>
  </section>;
  return <article className="study-slip">
    <header className="study-heading">
      <span className="study-kicker">#{note.id} · {typeName(note)}</span>
      <div className="actions">
        <button className="quiet-button" onClick={() => edit({ note })}><Icon name="edit" />{t("Edit")}</button>
        <button className="icon-button" aria-label={t("Delete study note")} onClick={() => ask(true)}><Icon name="trash" /></button>
      </div>
    </header>
    {confirm && <section className="study-confirm" role="alert">
      <p>{t("Delete this note, its links and its review history?")}</p>
      <div className="actions"><button autoFocus disabled={busy} onClick={() => ask(false)}>{t("Cancel")}</button>
        <button disabled={busy} onClick={() => void run(async () => {
          await post("/study/" + note.id + "/delete", { version: note.version });
          reload(); go("/study", { replace: true });
        })}>{t("Delete")}</button></div>
      {error && <p className="problem">{error}</p>}
    </section>}
    <h2 tabIndex={-1}>{note.title}</h2>
    {note.path && <a className="study-source" href={pageUrl(note.path)}><Icon name="library" />{note.source || note.path}</a>}
    <p className="study-body">{note.body}</p>
    {note.question && <section className="study-prompt"><h3>{t("Review question")}</h3><strong>{note.question}</strong>
      <small>{note.reviews ? plural(note.reviews, "{count} review", "{count} reviews") : t("New card")}</small></section>}
    {links(t("Linked ideas"), notes.filter(item => note.links.includes(item.id)))}
    {links(t("Links to this note"), notes.filter(item => item.links.includes(note.id)))}
    <div className="actions">
      <button onClick={() => edit({ link: note.id })}><Icon name="plus" />{t("New linked note")}</button>
      {!note.question && <button className="quiet-button" onClick={() => edit({ note })}><Icon name="study" />{t("Add review question")}</button>}
    </div>
  </article>;
}

function Practice({ queue, latest, finish }: { queue: Note[]; latest: Note[]; finish: () => void }) {
  const [index, advance] = useState(0);
  const [revealed, show] = useState(false);
  const [next, setNext] = useState<number | null>(null);
  const { busy, run, error } = useAction();
  const expected = queue[index];
  const card = latest.find(item => item.id === expected?.id && item.version === expected?.version);
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => { heading.current?.focus(); }, [index, revealed]);
  const ratings = [t("Again"), t("Hard"), t("Good"), t("Easy")];
  function grade(value: number) {
    if (!card || !revealed || busy) return;
    void run(async () => {
      const result = await post<{ due: number }>("/study/" + card.id + "/review", { version: card.version, grade: value });
      setNext(result.due);
      show(false);
      advance(index + 1);
    });
  }
  useEffect(() => {
    const key = (event: KeyboardEvent) => {
      if (!card || busy || event.repeat || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey ||
        document.querySelector("dialog[open], .overlay") || (event.target as Element)?.closest?.("input, textarea, select, [contenteditable]")) return;
      if (event.code === "Space" && !revealed && event.target === heading.current) {
        event.preventDefault(); show(true);
      } else if (revealed && /^[1-4]$/.test(event.key)) {
        event.preventDefault(); grade(Number(event.key) - 1);
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });
  return <main className="screen study practice">
    <header className="study-heading"><h1>{t("Spaced repetition")}</h1>
      {expected && <button disabled={busy} onClick={finish}><Icon name="close" />{t("Back to notes")}</button>}
    </header>
    <div className="study-heading"><span>{t("Session progress")}</span><strong>{index} / {queue.length}</strong></div>
    <progress aria-label={t("Session progress")} value={index} max={queue.length} />
    <article className="study-slip">
      {expected && !card ? <p role="alert">{t("This card changed or is no longer available. Return to your notes to refresh the queue.")}</p> : card ? <>
        <span className="study-kicker">{revealed ? t("Answer|study card") : t("Recall before revealing the answer")}</span>
        <h2 tabIndex={-1} ref={heading}>{card.question}</h2>
        {revealed ? <>
          <p className="study-body">{card.body}</p>
          <h3>{t("How well did you remember?")}</h3>
          <div className="study-ratings">{ratings.map((label, i) => <button key={label} disabled={busy} aria-keyshortcuts={String(i+1)}
            onClick={() => grade(i)}><span><kbd>{i+1}</kbd> {label}</span><small>{interval(card.minutes[i]!)}</small></button>)}</div>
        </> : <button aria-keyshortcuts="Space" className="primary" onClick={() => show(true)}><Icon name="eye" />{t("Reveal answer")}</button>}
        {error && <p role="alert" className="problem">{error}</p>}
      </> : <>
        <Icon name="check" size={32} /><h2 tabIndex={-1} ref={heading}>{t("Session complete")}</h2>
        <button className="primary" onClick={finish}>{t("Back to notes")}</button>
      </>}
    </article>
    {next && <p className="quiet" role="status">{t("Last card scheduled for {date}", { date: date(next) })}</p>}
  </main>;
}
