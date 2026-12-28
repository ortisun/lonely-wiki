// Highlights, as in a reader of books, and conversations about some words of a page. A person
// selects words and highlights them, with a note or without one, or comments on them. Their
// highlights are filled. What several people highlighted has a dotted line under it and how
// many did. Words that a conversation is about have a solid line.
import { MOST_QUOTE, type Passage, locate, passageAt } from "@lonely-wiki/core/passages";
import { type ReactNode, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";

import { type Comment, type Highlight, type Highlighted, type HighlightedDocument, post, remove, removeOnLeave } from "./api.ts";
import { type Loaded, useAction, useApi, useTitle, when } from "./hooks.ts";
import { Icon } from "./icons.tsx";
import { MentionArea } from "./mention-area.tsx";
import { type Only, notebookMarkdown, notebookOf, withoutRemoved } from "./notebook.ts";
import { type Item, pieces, readText, stretchOf, unwrap, wrap } from "./passage-dom.ts";
import { useStudy } from "./study.tsx";
import { pageUrl } from "./router.tsx";
import { plural, t } from "./words.ts";

/** The start of some words, for a place that has room for a line of them. */
export const excerpt = (words: string, most = 140): string => (words.length > most ? `${words.slice(0, most).trimEnd()}…` : words);

interface Open {
  top: number;
  left: number;
  passage: Passage;
  /** What is already at these words. A selection has none of it. */
  mine: Highlight | null;
  people: number;
  threads: Comment[];
  form: "note" | "comment" | null;
  /** The mark it was opened from, where the keyboard goes back to. */
  from: HTMLElement | null;
}

const WIDTH = 340;

/** Go to a mark of the page and put the keyboard on it. */
export function showMark(selector: string): void {
  const mark = document.querySelector<HTMLElement>(`mark.hl${selector}[tabindex]`) ?? document.querySelector<HTMLElement>(`mark.hl${selector}`);
  mark?.scrollIntoView({ block: "center" });
  mark?.focus({ preventScroll: true });
}

/**
 * The text of a page with what is marked in it. `children` is the text, drawn once: the marks
 * are put in the page that is there, since drawing it again would restart every diagram.
 */
export function PassageLayer({ path, html, highlighted, said, mayComment, onLost, children }: {
  path: string; html: string; highlighted: Loaded<Highlighted>; said: Loaded<Comment[]>; mayComment: boolean;
  /** The conversations whose words are no longer in the page. */
  onLost: (ids: readonly number[]) => void; children: ReactNode;
}) {
  const study = useStudy();
  const holder = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState<Open | null>(null);
  const { busy, error, run, clear } = useAction();
  const root = () => holder.current?.querySelector<HTMLElement>(":scope > .prose") ?? null;
  const marks = highlighted.data;
  const threads = said.data;

  useLayoutEffect(() => {
    const prose = root();
    if (!prose) return;
    unwrap(prose);
    const read = readText(prose);
    const items: Item[] = [];
    for (const one of marks?.mine ?? []) {
      const at = locate(read.text, one);
      if (at) items.push({ kind: "mine", id: one.id, ...at });
    }
    for (const [index, one] of (marks?.popular ?? []).entries()) {
      const at = locate(read.text, one);
      if (at) items.push({ kind: "popular", index, people: one.people, ...at });
    }
    const lost: number[] = [];
    for (const one of threads ?? []) {
      if (!one.passage || one.resolved_at) continue;
      const at = locate(read.text, one.passage);
      if (at) items.push({ kind: "comment", id: one.id, ...at });
      else lost.push(one.id);
    }
    wrap(read, pieces(items));
    onLost(lost);
    // The list of the highlights of a person links to one of them.
    const asked = new URLSearchParams(location.search).get("highlight");
    if (asked && marks) showMark(`[data-mine="${Number(asked)}"]`);
  }, [html, marks, threads, onLost]);

  /** Where a box opens: under some words, inside the width of the text. */
  const under = (rect: DOMRect): { top: number; left: number } => {
    const box = holder.current?.getBoundingClientRect() ?? rect;
    return { top: rect.bottom - box.top + 6, left: Math.max(0, Math.min(rect.left - box.left, box.width - Math.min(WIDTH, box.width))) };
  };

  // A selection inside the text offers what can be done with it.
  useEffect(() => {
    let pressed = false;
    let timer = 0;
    const look = () => {
      const selection = getSelection();
      const prose = root();
      if (!prose || !selection || selection.isCollapsed || !selection.rangeCount) {
        setOpen((now) => (now && !now.form && !now.from ? null : now));
        return;
      }
      const range = selection.getRangeAt(0);
      if (!prose.contains(range.startContainer) || !prose.contains(range.endContainer)) return;
      const read = readText(prose);
      const stretch = stretchOf(read, range);
      const passage = stretch && passageAt(read.text, stretch.start, stretch.end);
      if (!passage) return;
      const rects = range.getClientRects();
      clear();
      setOpen({ ...under(rects[rects.length - 1] ?? range.getBoundingClientRect()), passage, mine: null, people: 0, threads: [], form: null, from: null });
    };
    const changed = () => {
      clearTimeout(timer);
      // While the pointer is down the selection still grows, and a box under it would be in the way.
      if (!pressed) timer = window.setTimeout(look, 200);
    };
    const down = (event: PointerEvent) => {
      pressed = true;
      if (!(event.target as Element).closest?.(".passage-box")) setOpen(null);
    };
    const up = () => {
      pressed = false;
      changed();
    };
    document.addEventListener("selectionchange", changed);
    document.addEventListener("pointerdown", down);
    document.addEventListener("pointerup", up);
    return () => {
      clearTimeout(timer);
      document.removeEventListener("selectionchange", changed);
      document.removeEventListener("pointerdown", down);
      document.removeEventListener("pointerup", up);
    };
  }, [clear]);

  const close = useCallback((back = true) => {
    setOpen((now) => {
      if (back) now?.from?.focus({ preventScroll: true });
      return null;
    });
  }, []);
  useEffect(() => {
    if (!open) return;
    const keys = (event: KeyboardEvent) => {
      if (event.key === "Escape") close();
    };
    document.addEventListener("keydown", keys);
    return () => document.removeEventListener("keydown", keys);
  }, [open, close]);

  /** Open what is at a mark of the page. */
  const openMark = (mark: HTMLElement) => {
    const mine = marks?.mine.find((one) => String(one.id) === mark.dataset.mine) ?? null;
    const many = marks?.popular[Number(mark.dataset.popular ?? -1)] ?? null;
    const about = (threads ?? []).filter((one) => (mark.dataset.comments ?? "").split(" ").includes(String(one.id)));
    const passage = mine ?? many ?? about[0]?.passage;
    if (!passage) return;
    clear();
    setOpen({ ...under(mark.getBoundingClientRect()), passage, mine, people: many?.people ?? 0, threads: about, form: null, from: mark });
  };
  const done = (reload: () => void) => {
    reload();
    getSelection()?.removeAllRanges();
    close();
  };
  const highlight = (note = "") => open && run(async () => {
    await post("/highlights", { path, ...open.passage, note });
    done(highlighted.reload);
  });

  return (
    <div className="passages" ref={holder}
      onClick={(event) => {
        const mark = (event.target as Element).closest<HTMLElement>("mark.hl");
        if (mark && getSelection()?.isCollapsed !== false) openMark(mark);
      }}
      onKeyDown={(event) => {
        const mark = event.target as HTMLElement;
        if (!mark.matches("mark.hl") || (event.key !== "Enter" && event.key !== " ")) return;
        event.preventDefault();
        openMark(mark);
      }}>
      {children}
      {open && (
        <Box key={`${open.top}:${open.left}:${open.form}`} open={open} mayComment={mayComment} busy={busy} error={error} least={marks?.least ?? 0}
          onStudy={() => { study({ path, body: open.mine?.note || open.passage.quote }); getSelection()?.removeAllRanges(); close(false); }}
          onForm={(form) => setOpen({ ...open, form })} onClose={close} onHighlight={highlight}
          onNote={(note) => open.mine && run(async () => { await post(`/highlights/${open.mine?.id}`, { note }); done(highlighted.reload); })}
          onRemove={() => open.mine && run(async () => { await remove(`/highlights/${open.mine?.id}`); done(highlighted.reload); })}
          onComment={(text) => run(async () => { await post("/comments", { path, text, passage: open.passage }); done(said.reload); })} />
      )}
    </div>
  );
}

function Box({ onStudy, open, mayComment, busy, error, least, onForm, onClose, onHighlight, onNote, onRemove, onComment }: {
  onStudy: () => void; open: Open; mayComment: boolean; busy: boolean; error: string; least: number;
  onForm: (form: Open["form"]) => void; onClose: () => void; onHighlight: (note?: string) => void; onNote: (note: string) => void; onRemove: () => void; onComment: (text: string) => void;
}) {
  const box = useRef<HTMLElement | null>(null);
  const hold = (node: HTMLElement | null) => { box.current = node; };
  const [words, setWords] = useState(open.form === "note" ? open.mine?.note ?? "" : "");
  const selection = !open.from;
  // A box opened from a mark takes the keyboard. One over a selection leaves it where it is,
  // or the selection would be lost.
  useEffect(() => {
    if (open.from || open.form) (box.current?.querySelector<HTMLElement>("textarea") ?? box.current)?.focus({ preventScroll: true });
  }, [open.from, open.form]);
  const place = { top: open.top, left: open.left };
  const problem = error && <p className="problem" role="alert">{error}</p>;
  // The buttons must not take the selection away before they act on it.
  const keep = { onMouseDown: (event: { preventDefault: () => void }) => event.preventDefault() };

  if (open.form) {
    const note = open.form === "note";
    const send = () => (note ? (open.mine ? onNote(words) : onHighlight(words)) : onComment(words));
    return (
      <form ref={hold} className="passage-box" style={place} role="dialog" aria-label={note ? t("A note about a passage") : t("A comment on a passage")}
        onSubmit={(event) => { event.preventDefault(); send(); }}>
        <blockquote>{excerpt(open.passage.quote)}</blockquote>
        {note ? (
          <label>{t("Note, for you alone")}<textarea rows={3} maxLength={2000} value={words} onChange={(event) => setWords(event.target.value)}
            onKeyDown={(event) => { if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) send(); }} /></label>
        ) : (
          <label>{t("Comment on this passage")}<MentionArea rows={3} maxLength={10_000} value={words} onChange={setWords} placeholder={t("Markdown, [[links]], and @ to mention a person")}
            onKeyDown={(event) => { if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) send(); }} /></label>
        )}
        <p className="quiet">{note ? t("Only you see your highlights and your notes.") : t("Everyone who reads this page sees the comment.")}</p>
        <div className="actions">
          <button className="primary" disabled={busy || (!note && !words.trim())}>{note ? t("Save the note") : t("Comment")}</button>
          <button type="button" className="quiet-button" onClick={() => (selection ? onClose() : onForm(null))}>{t("Cancel")}</button>
        </div>
        {problem}
      </form>
    );
  }

  if (selection) {
    const long = open.passage.quote.length > MOST_QUOTE;
    return (
      <div ref={hold} className="passage-box passage-tools" style={place} role="toolbar" aria-label={t("The selected words")}>
        {long ? <p className="quiet">{t("Select a shorter passage: up to {count} characters.", { count: MOST_QUOTE.toLocaleString() })}</p> : <>
          <button {...keep} disabled={busy} onClick={() => onHighlight()}><Icon name="highlight" />{t("Highlight")}</button>
          <button {...keep} disabled={busy} onClick={() => onForm("note")}><Icon name="note" />{t("Add a note")}</button>
          <button {...keep} disabled={busy} onClick={onStudy}><Icon name="study" />{t("Study")}</button>
          {mayComment && <button {...keep} disabled={busy} onClick={() => onForm("comment")}><Icon name="comment" />{t("Comment")}</button>}
        </>}
        {problem}
      </div>
    );
  }

  return (
    <div ref={hold} className="passage-box" style={place} role="dialog" aria-label={t("A passage of the page")} tabIndex={-1}>
      {open.people > 0 && <p><strong>{plural(open.people, "{count} person highlighted this passage.", "{count} people highlighted this passage.")}</strong></p>}
      {open.mine && <>
        <p className="quiet">{t("Your highlight, {when}", { when: when(open.mine.created_at) })}</p>
        {open.mine.note && <p className="note">{open.mine.note}</p>}
      </>}
      {open.threads.length > 0 && (
        <ul aria-label={t("Comments on this passage")}>
          {open.threads.map((one) => (
            <li key={one.id}><a href={`#comment-${one.id}`} onClick={() => onClose()}><strong>{one.author}</strong>: {excerpt(one.text, 80)}</a></li>
          ))}
        </ul>
      )}
      <div className="actions">
        {open.mine ? <>
          <button disabled={busy} onClick={() => onForm("note")}><Icon name="note" />{open.mine.note ? t("Edit the note") : t("Add a note")}</button>
          <button disabled={busy} onClick={onRemove}>{t("Remove the highlight")}</button>
        </> : <button disabled={busy} onClick={() => onHighlight()}><Icon name="highlight" />{open.people > 0 ? t("Highlight it too") : t("Highlight")}</button>}
        <button disabled={busy} onClick={onStudy}><Icon name="study" />{t("Study")}</button>
        {mayComment && <button disabled={busy} onClick={() => onForm("comment")}><Icon name="comment" />{t("Comment")}</button>}
        <button className="quiet-button" onClick={() => onClose()}>{t("Close")}</button>
      </div>
      {open.people > 0 && least > 0 && <p className="quiet">{t("A passage is underlined once {count} people highlighted it. Nobody sees who did.", { count: least })}</p>}
      {problem}
    </div>
  );
}

/** The highlights of the reader in this page, in the margin: a way to each one without a pointer. */
export function MyHighlights({ highlighted }: { highlighted: Loaded<Highlighted> }) {
  const { busy, error, run } = useAction();
  return (
    <>
      <ul className="my-highlights">
        {highlighted.data?.mine.map((one) => (
          <li key={one.id}>
            {one.found ? <button className="quiet-button" onClick={() => showMark(`[data-mine="${one.id}"]`)}>{excerpt(one.quote, 70)}</button> : <>
              <span>{excerpt(one.quote, 70)}</span>
              <span className="quiet">{t("These words are no longer in the page.")} <button className="quiet-button" disabled={busy} onClick={() => void run(async () => { await remove(`/highlights/${one.id}`); highlighted.reload(); })}>{t("Remove")}</button></span>
            </>}
            {one.note && <span className="quiet note">{excerpt(one.note, 120)}</span>}
          </li>
        ))}
      </ul>
      <p><a href="/highlights">{t("Open the notebook")}</a></p>
      {error && <p className="problem" role="alert">{error}</p>}
    </>
  );
}

/** Everything a person highlighted, document by document: the notebook of a reader. */
export function HighlightsScreen() {
  const study = useStudy();
  const { data, error, reload } = useApi<HighlightedDocument[]>("/highlights");
  const { busy, error: failure, run } = useAction();
  const [only, setOnly] = useState<Only>("all");
  const [find, setFind] = useState("");
  // The highlight whose note is being written, with the words so far.
  const [writing, setWriting] = useState<{ id: number; words: string } | null>(null);
  // What was removed here and may still come back: it leaves the wiki when the person leaves the notebook.
  const [removed, setRemoved] = useState<ReadonlySet<number>>(new Set());
  const leaving = useRef(removed);
  leaving.current = removed;
  useEffect(() => {
    const leave = () => {
      for (const id of leaving.current) removeOnLeave(`/highlights/${id}`);
      leaving.current = new Set();
    };
    window.addEventListener("pagehide", leave);
    return () => {
      window.removeEventListener("pagehide", leave);
      leave();
    };
  }, []);
  useTitle(t("Notebook"));
  const kept = withoutRemoved(data ?? [], removed);
  const book = { ...notebookOf(kept, only, find), shown: notebookOf(data ?? [], only, find).shown };
  const put = (id: number, gone: boolean) => setRemoved((now) => {
    const next = new Set(now);
    if (gone) next.add(id); else next.delete(id);
    return next;
  });
  const exported = withoutRemoved(book.shown, removed);
  const download = () => {
    const text = notebookMarkdown(exported, {
      title: t("Notebook"), open: t("Open in the page"), day: when,
      link: (path, highlight) => new URL(`${pageUrl(path)}${highlight ? `?highlight=${highlight}` : ""}`, location.origin).href,
    });
    const address = URL.createObjectURL(new Blob([text], { type: "text/markdown;charset=utf-8" }));
    const anchor = document.createElement("a");
    anchor.href = address;
    anchor.download = `${t("notebook|the name of a file")}-${new Date().toISOString().slice(0, 10)}.md`;
    anchor.click();
    URL.revokeObjectURL(address);
  };
  const save = () => writing && run(async () => {
    await post(`/highlights/${writing.id}`, { note: writing.words.trim() });
    setWriting(null);
    reload();
  });
  return (
    <main className="screen highlights">
      <h1>{t("Notebook")}</h1>
      <a href="/study"><Icon name="study" /> {t("Study notes")}</a>
      <p className="quiet">{t("Your highlights and your notes, page by page, each with the way to its passage. Only you see it.")}</p>
      {error && <p className="problem" role="alert">{error.message}</p>}
      {failure && <p className="problem" role="alert">{failure}</p>}
      {data && !data.length && (
        <div className="panel">
          <p><strong>{t("Nothing highlighted yet.")}</strong></p>
          <p>{t("Open a page, select some words and choose Highlight. A note can go with them.")}</p>
        </div>
      )}
      {book.highlights > 0 && (
        <>
          <p>{plural(book.highlights, "{count} highlight", "{count} highlights")}, {plural(book.notes, "{count} with a note", "{count} with a note")}, {plural(book.pages, "in {count} page", "in {count} pages")}</p>
          <div className="notebook-bar">
            <div className="segmented" role="group" aria-label={t("What the notebook shows")}>
              <button aria-pressed={only === "all"} onClick={() => setOnly("all")}>{t("Everything|in the notebook")}</button>
              <button aria-pressed={only === "notes"} onClick={() => setOnly("notes")}>{t("Only notes")}</button>
            </div>
            <input type="search" aria-label={t("Find in the notebook")} placeholder={t("Find in the notebook")} value={find} onChange={(event) => setFind(event.target.value)} />
            <button disabled={!exported.length} onClick={download}><Icon name="download" />{t("Export as Markdown")}</button>
          </div>
          {!book.shown.length && (
            <p className="quiet" role="status">{only === "notes" && !book.notes ? t("No highlight has a note yet. Choose Add a note under a highlight.") : t("Nothing in the notebook has these words.")}</p>
          )}
        </>
      )}
      {book.shown.map((one) => (
        <section key={one.path} aria-label={one.title}>
          <h2><a href={pageUrl(one.path)}>{one.title}</a></h2>
          <ul>
            {one.highlights.map((highlight) => {
              const place = `${pageUrl(one.path)}?highlight=${highlight.id}`;
              if (removed.has(highlight.id)) {
                return (
                  <li key={highlight.id} className="taken-out">
                    <p className="quiet">{t("Removed: {words}", { words: excerpt(highlight.quote, 80) })}
                      <button className="quiet-button" autoFocus onClick={() => put(highlight.id, false)}>{t("Undo")}</button></p>
                  </li>
                );
              }
              return (
                <li key={highlight.id}>
                  <blockquote><a href={place}>{highlight.quote}</a></blockquote>
                  {writing?.id === highlight.id ? (
                    <form onSubmit={(event) => { event.preventDefault(); void save(); }}>
                      <label>{t("Note, for you alone")}<textarea rows={3} maxLength={2000} autoFocus value={writing.words} onChange={(event) => setWriting({ id: highlight.id, words: event.target.value })}
                        onKeyDown={(event) => {
                          if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) void save();
                          if (event.key === "Escape") setWriting(null);
                        }} /></label>
                      <div className="actions">
                        <button className="primary" disabled={busy}>{t("Save the note")}</button>
                        <button type="button" className="quiet-button" onClick={() => setWriting(null)}>{t("Cancel")}</button>
                      </div>
                    </form>
                  ) : highlight.note && <p className="note">{highlight.note}</p>}
                  <p className="quiet line">{when(highlight.created_at)}
                    <a href={place}>{t("Open in the page")}</a>
                    <button className="quiet-button" onClick={() => study({ path: one.path, body: highlight.note || highlight.quote })}><Icon name="study" />{t("New study note")}</button>
                    {writing?.id !== highlight.id && <button className="quiet-button" disabled={busy} onClick={() => setWriting({ id: highlight.id, words: highlight.note })}>{highlight.note ? t("Edit the note") : t("Add a note")}</button>}
                    <button className="quiet-button" disabled={busy} onClick={() => { if (writing?.id === highlight.id) setWriting(null); put(highlight.id, true); }}>{t("Remove")}</button></p>
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </main>
  );
}
